#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMTime,
    CMVideoFormatDescriptionCreateFromH264ParameterSets,
    CMVideoFormatDescriptionCreateFromHEVCParameterSets, CMVideoFormatDescriptionGetDimensions,
    kCMBlockBufferAssureMemoryNowFlag,
};
#[cfg(test)]
use objc2_core_media::{kCMVideoCodecType_H264, kCMVideoCodecType_HEVC};
use objc2_core_video::{
    CVImageBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTDecodeFrameFlags, VTDecodeInfoFlags, VTDecompressionOutputCallbackRecord,
    VTDecompressionSession, kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder,
};

use super::h264::Picture;
use super::wide_picture::{Depth, Image, Images, Subsampling, WidePicture};

#[cfg(test)]
pub(super) fn hardware_decodes(hevc: bool) -> bool {
    let codec = if hevc {
        kCMVideoCodecType_HEVC
    } else {
        kCMVideoCodecType_H264
    };
    unsafe { objc2_video_toolbox::VTIsHardwareDecodeSupported(codec) }
}

const SESSIONS: usize = 16;
const IN_FLIGHT: usize = 8;

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

struct Slot(bool);

impl Slot {
    fn take(force: bool) -> Option<Self> {
        if force {
            return Some(Self(false));
        }
        ACTIVE
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                (count < SESSIONS).then_some(count + 1)
            })
            .ok()
            .map(|_| Self(true))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.0 {
            ACTIVE.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    H264,
    Hevc,
}

impl Kind {
    fn nal_type(self, nal: &[u8]) -> Option<u8> {
        let head = *nal.first()?;
        Some(match self {
            Self::H264 => head & 0x1f,
            Self::Hevc => (head >> 1) & 0x3f,
        })
    }

    const fn parameter_rank(self, kind: u8) -> Option<usize> {
        match (self, kind) {
            (Self::H264, 7) | (Self::Hevc, 32) => Some(0),
            (Self::H264, 8) | (Self::Hevc, 33) => Some(1),
            (Self::Hevc, 34) => Some(2),
            _ => None,
        }
    }

    const fn ranks(self) -> usize {
        match self {
            Self::H264 => 2,
            Self::Hevc => 3,
        }
    }

    const fn picture(self, kind: u8) -> bool {
        match self {
            Self::H264 => matches!(kind, 1..=5),
            Self::Hevc => kind < 32,
        }
    }
}

type Sets = [Vec<Vec<u8>>; 3];

fn split(data: &[u8], length_size: usize) -> Vec<&[u8]> {
    if length_size == 0 {
        return super::h264::annexb_nals(data);
    }
    let mut nals = Vec::new();
    let mut rest = data;
    while rest.len() > length_size {
        let (head, tail) = rest.split_at(length_size);
        let size = head
            .iter()
            .fold(0usize, |total, byte| (total << 8) | usize::from(*byte));
        let Some(nal) = tail.get(..size) else {
            break;
        };
        if !nal.is_empty() {
            nals.push(nal);
        }
        rest = &tail[size..];
    }
    nals
}

fn avcc_sets(avcc: &[u8]) -> Option<Sets> {
    let mut sets = Sets::default();
    let count = usize::from(*avcc.get(5)? & 0x1f);
    let mut at = 6;
    for (rank, set) in sets.iter_mut().take(2).enumerate() {
        let count = if rank == 0 {
            count
        } else {
            let count = usize::from(*avcc.get(at)?);
            at += 1;
            count
        };
        for _ in 0..count {
            let size = usize::from(u16::from_be_bytes([*avcc.get(at)?, *avcc.get(at + 1)?]));
            set.push(avcc.get(at + 2..at + 2 + size)?.to_vec());
            at += 2 + size;
        }
    }
    Some(sets)
}

fn describe(kind: Kind, sets: &Sets) -> Option<CFRetained<CMFormatDescription>> {
    if sets[..kind.ranks()].iter().any(Vec::is_empty) {
        return None;
    }
    let all: Vec<&[u8]> = sets.iter().flatten().map(Vec::as_slice).collect();
    let pointers: Vec<NonNull<u8>> = all.iter().map(|nal| NonNull::from(*nal).cast()).collect();
    let sizes: Vec<usize> = all.iter().map(|nal| nal.len()).collect();
    let mut out: *const CMFormatDescription = ptr::null();
    let status = unsafe {
        match kind {
            Kind::H264 => CMVideoFormatDescriptionCreateFromH264ParameterSets(
                None,
                all.len(),
                NonNull::from(pointers.as_slice()).cast(),
                NonNull::from(sizes.as_slice()).cast(),
                4,
                NonNull::from(&mut out),
            ),
            Kind::Hevc => CMVideoFormatDescriptionCreateFromHEVCParameterSets(
                None,
                all.len(),
                NonNull::from(pointers.as_slice()).cast(),
                NonNull::from(sizes.as_slice()).cast(),
                4,
                None,
                NonNull::from(&mut out),
            ),
        }
    };
    if status != 0 {
        return None;
    }
    NonNull::new(out.cast_mut()).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

#[derive(Default)]
struct Sink {
    frames: Vec<(usize, CFRetained<CVImageBuffer>)>,
    failure: Option<String>,
    pending: usize,
}

#[derive(Default)]
struct Shared {
    sink: Mutex<Sink>,
    returned: Condvar,
}

unsafe extern "C-unwind" fn decoded(
    sink: *mut c_void,
    frame: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _time: CMTime,
    _duration: CMTime,
) {
    let shared = unsafe { &*sink.cast::<Shared>() };
    let Ok(mut sink) = shared.sink.lock() else {
        return;
    };
    sink.pending = sink.pending.saturating_sub(1);
    shared.returned.notify_all();
    match NonNull::new(image) {
        Some(image) if status == 0 => {
            let image = unsafe { CFRetained::retain(image) };
            sink.frames.push((frame.addr(), image));
        }
        _ => {
            let reason = if status != 0 {
                format!("VideoToolbox could not decode a frame (status {status})")
            } else if flags.contains(VTDecodeInfoFlags::FrameDropped) {
                "VideoToolbox dropped a frame".to_owned()
            } else {
                "VideoToolbox returned no picture".to_owned()
            };
            sink.failure.get_or_insert(reason);
        }
    }
}

struct Session {
    decompressor: CFRetained<VTDecompressionSession>,
    shared: Box<Shared>,
    size: (usize, usize),
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            self.decompressor.wait_for_asynchronous_frames();
            self.decompressor.invalidate();
        }
    }
}

fn number(value: u32) -> CFRetained<CFNumber> {
    CFNumber::new_i32(value as i32)
}

impl Session {
    fn open(format: &CMFormatDescription, wide: bool) -> Option<Self> {
        let shared = Box::new(Shared::default());
        let require: &CFType = CFBoolean::new(true);
        let specification = CFDictionary::<CFString, CFType>::from_slices(
            &[unsafe { kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder }],
            &[require],
        );
        let formats = if wide {
            [
                number(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
                number(kCVPixelFormatType_420YpCbCr10BiPlanarFullRange),
            ]
        } else {
            [
                number(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange),
                number(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange),
            ]
        };
        let list = CFArray::from_retained_objects(&formats);
        let list: &CFType = &list;
        let attributes = CFDictionary::<CFString, CFType>::from_slices(
            &[unsafe { kCVPixelBufferPixelFormatTypeKey }],
            &[list],
        );
        let record = VTDecompressionOutputCallbackRecord {
            decompressionOutputCallback: Some(decoded),
            decompressionOutputRefCon: ptr::from_ref::<Shared>(&shared).cast_mut().cast(),
        };
        let mut raw: *mut VTDecompressionSession = ptr::null_mut();
        let status = unsafe {
            VTDecompressionSession::create(
                None,
                format,
                Some(specification.as_opaque()),
                Some(attributes.as_opaque()),
                &raw const record,
                NonNull::from(&mut raw),
            )
        };
        if status != 0 {
            return None;
        }
        let decompressor = NonNull::new(raw).map(|raw| unsafe { CFRetained::from_raw(raw) })?;
        let dimensions = unsafe { CMVideoFormatDescriptionGetDimensions(format) };
        Some(Self {
            decompressor,
            shared,
            size: (
                usize::try_from(dimensions.width).ok()?,
                usize::try_from(dimensions.height).ok()?,
            ),
        })
    }

    fn submit(
        &self,
        format: &CMFormatDescription,
        data: &[u8],
        index: usize,
    ) -> Result<(), String> {
        let failed =
            |what: &str, status: i32| format!("VideoToolbox could not {what} (status {status})");
        let mut block: *mut CMBlockBuffer = ptr::null_mut();
        let status = unsafe {
            CMBlockBuffer::create_with_memory_block(
                None,
                ptr::null_mut(),
                data.len(),
                None,
                ptr::null(),
                0,
                data.len(),
                kCMBlockBufferAssureMemoryNowFlag,
                NonNull::from(&mut block),
            )
        };
        let block = NonNull::new(block)
            .filter(|_| status == 0)
            .map(|raw| unsafe { CFRetained::from_raw(raw) })
            .ok_or_else(|| failed("allocate a sample", status))?;
        let status = unsafe {
            CMBlockBuffer::replace_data_bytes(NonNull::from(data).cast(), &block, 0, data.len())
        };
        if status != 0 {
            return Err(failed("copy a sample", status));
        }
        let size = data.len();
        let mut sample: *mut CMSampleBuffer = ptr::null_mut();
        let status = unsafe {
            CMSampleBuffer::create_ready(
                None,
                Some(&block),
                Some(format),
                1,
                0,
                ptr::null(),
                1,
                &raw const size,
                NonNull::from(&mut sample),
            )
        };
        let sample = NonNull::new(sample)
            .filter(|_| status == 0)
            .map(|raw| unsafe { CFRetained::from_raw(raw) })
            .ok_or_else(|| failed("wrap a sample", status))?;
        self.throttle()?;
        let status = unsafe {
            self.decompressor.decode_frame(
                &sample,
                VTDecodeFrameFlags::Frame_EnableAsynchronousDecompression,
                ptr::without_provenance_mut(index),
                ptr::null_mut(),
            )
        };
        if status != 0 {
            self.returned();
            return Err(failed("decode a frame", status));
        }
        Ok(())
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Sink>, String> {
        self.shared
            .sink
            .lock()
            .map_err(|_| "VideoToolbox stopped unexpectedly".to_owned())
    }

    fn throttle(&self) -> Result<(), String> {
        let mut sink = self.lock()?;
        while sink.pending >= IN_FLIGHT && sink.failure.is_none() {
            let (guard, wait) = self
                .shared
                .returned
                .wait_timeout(sink, Duration::from_secs(5))
                .map_err(|_| "VideoToolbox stopped unexpectedly".to_owned())?;
            sink = guard;
            if wait.timed_out() {
                return Err("VideoToolbox stopped returning frames".to_owned());
            }
        }
        sink.pending += 1;
        Ok(())
    }

    fn returned(&self) {
        if let Ok(mut sink) = self.shared.sink.lock() {
            sink.pending = sink.pending.saturating_sub(1);
        }
    }

    fn take(&self, depth: Depth, out: &mut Images) -> Result<(), String> {
        let frames = {
            let mut sink = self.lock()?;
            if let Some(failure) = sink.failure.take() {
                return Err(failure);
            }
            std::mem::take(&mut sink.frames)
        };
        for (index, image) in frames {
            out.push((convert(&image, self.size, depth)?, index));
        }
        Ok(())
    }

    fn wait(&self) -> Result<(), String> {
        let status = unsafe { self.decompressor.wait_for_asynchronous_frames() };
        if status == 0 {
            Ok(())
        } else {
            Err(format!(
                "VideoToolbox could not finish decoding (status {status})"
            ))
        }
    }
}

fn plane(image: &CVImageBuffer, index: usize, rows: usize, row_bytes: usize) -> Option<&[u8]> {
    let base = CVPixelBufferGetBaseAddressOfPlane(image, index).cast::<u8>();
    let stride = CVPixelBufferGetBytesPerRowOfPlane(image, index);
    if base.is_null()
        || rows == 0
        || stride < row_bytes
        || CVPixelBufferGetHeightOfPlane(image, index) < rows
    {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(base, stride * (rows - 1) + row_bytes) })
}

fn rows(data: &[u8], stride: usize, rows: usize, row_bytes: usize) -> impl Iterator<Item = &[u8]> {
    (0..rows).map(move |row| &data[row * stride..row * stride + row_bytes])
}

fn convert(image: &CVImageBuffer, limit: (usize, usize), depth: Depth) -> Result<Image, String> {
    let status = unsafe { CVPixelBufferLockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly) };
    if status != 0 {
        return Err(format!(
            "VideoToolbox returned a picture that could not be read (status {status})"
        ));
    }
    let result = read(image, limit, depth);
    unsafe { CVPixelBufferUnlockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly) };
    result.ok_or_else(|| "VideoToolbox returned a picture Kimoyo cannot read".to_owned())
}

fn read(image: &CVImageBuffer, limit: (usize, usize), depth: Depth) -> Option<Image> {
    let width = CVPixelBufferGetWidth(image).min(limit.0);
    let height = CVPixelBufferGetHeight(image).min(limit.1);
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let format = CVPixelBufferGetPixelFormatType(image);
    let sample = if [
        kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    ]
    .contains(&format)
    {
        1
    } else if [
        kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
        kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    ]
    .contains(&format)
    {
        2
    } else {
        return None;
    };
    let luma_stride = CVPixelBufferGetBytesPerRowOfPlane(image, 0);
    let chroma_stride = CVPixelBufferGetBytesPerRowOfPlane(image, 1);
    let luma = plane(image, 0, height, width * sample)?;
    let chroma = plane(image, 1, chroma_height, chroma_width * 2 * sample)?;
    if sample == 1 {
        let mut y = Vec::with_capacity(width * height);
        for row in rows(luma, luma_stride, height, width) {
            y.extend_from_slice(row);
        }
        let mut u = Vec::with_capacity(chroma_width * chroma_height);
        let mut v = Vec::with_capacity(chroma_width * chroma_height);
        for row in rows(chroma, chroma_stride, chroma_height, chroma_width * 2) {
            for pair in row.as_chunks::<2>().0 {
                u.push(pair[0]);
                v.push(pair[1]);
            }
        }
        return Some(Image::Eight(Picture {
            width,
            height,
            y,
            u,
            v,
        }));
    }
    let value = |pair: &[u8; 2]| u16::from_le_bytes(*pair) >> 6;
    if depth == Depth::Eight {
        let narrow = |pair: &[u8; 2]| ((value(pair) + 2) >> 2).min(255) as u8;
        let mut y = Vec::with_capacity(width * height);
        for row in rows(luma, luma_stride, height, width * 2) {
            y.extend(row.as_chunks::<2>().0.iter().map(narrow));
        }
        let mut u = Vec::with_capacity(chroma_width * chroma_height);
        let mut v = Vec::with_capacity(chroma_width * chroma_height);
        for row in rows(chroma, chroma_stride, chroma_height, chroma_width * 4) {
            for quad in row.as_chunks::<4>().0 {
                u.push(narrow(&[quad[0], quad[1]]));
                v.push(narrow(&[quad[2], quad[3]]));
            }
        }
        return Some(Image::Eight(Picture {
            width,
            height,
            y,
            u,
            v,
        }));
    }
    let mut y = Vec::with_capacity(width * height);
    for row in rows(luma, luma_stride, height, width * 2) {
        y.extend(row.as_chunks::<2>().0.iter().map(value));
    }
    let mut u = Vec::with_capacity(chroma_width * chroma_height);
    let mut v = Vec::with_capacity(chroma_width * chroma_height);
    for row in rows(chroma, chroma_stride, chroma_height, chroma_width * 4) {
        for quad in row.as_chunks::<4>().0 {
            u.push(value(&[quad[0], quad[1]]));
            v.push(value(&[quad[2], quad[3]]));
        }
    }
    WidePicture::new((width, height), 10, Subsampling::Yuv420, [y, u, v])
        .ok()
        .map(Image::Wide)
}

pub struct Decoder {
    kind: Kind,
    length_size: usize,
    wide: bool,
    depth: Depth,
    sets: Sets,
    format: Option<CFRetained<CMFormatDescription>>,
    session: Option<Session>,
    ready: Images,
    started: bool,
    skipping: bool,
    _slot: Slot,
}

impl Decoder {
    pub fn h264(avcc: &[u8], length_size: usize, depth: Depth, force: bool) -> Option<Self> {
        let sets = if avcc.is_empty() {
            Sets::default()
        } else {
            avcc_sets(avcc)?
        };
        Self::open(Kind::H264, sets, length_size, false, depth, force)
    }

    pub fn hevc(
        nals: &[Vec<u8>],
        length_size: u8,
        wide: bool,
        depth: Depth,
        force: bool,
    ) -> Option<Self> {
        let mut sets = Sets::default();
        for nal in nals {
            if let Some(rank) = Kind::Hevc
                .nal_type(nal)
                .and_then(|kind| Kind::Hevc.parameter_rank(kind))
            {
                sets[rank].push(nal.clone());
            }
        }
        Self::open(
            Kind::Hevc,
            sets,
            usize::from(length_size),
            wide,
            depth,
            force,
        )
    }

    fn open(
        kind: Kind,
        sets: Sets,
        length_size: usize,
        wide: bool,
        depth: Depth,
        force: bool,
    ) -> Option<Self> {
        let slot = Slot::take(force)?;
        let mut decoder = Self {
            kind,
            length_size,
            wide,
            depth,
            sets,
            format: None,
            session: None,
            ready: Vec::new(),
            started: false,
            skipping: false,
            _slot: slot,
        };
        if decoder.sets.iter().any(|set| !set.is_empty()) {
            decoder.prepare().ok()?;
        }
        Some(decoder)
    }

    fn learn(&mut self, found: Sets) {
        for (rank, set) in found.into_iter().enumerate() {
            if !set.is_empty() && self.sets[rank] != set {
                self.sets[rank] = set;
                self.format = None;
            }
        }
    }

    fn prepare(&mut self) -> Result<(), String> {
        if self.format.is_none() {
            let format = describe(self.kind, &self.sets)
                .ok_or_else(|| "VideoToolbox could not read the parameter sets".to_owned())?;
            if let Some(session) = &self.session {
                if !unsafe { session.decompressor.can_accept_format_description(&format) } {
                    self.retire()?;
                }
            }
            self.format = Some(format);
        }
        if self.session.is_none() {
            let format = self
                .format
                .as_deref()
                .ok_or_else(|| "VideoToolbox has no format".to_owned())?;
            self.session = Some(
                Session::open(format, self.wide)
                    .ok_or_else(|| "VideoToolbox refused the stream".to_owned())?,
            );
        }
        Ok(())
    }

    fn retire(&mut self) -> Result<(), String> {
        if let Some(session) = self.session.take() {
            session.wait()?;
            session.take(self.depth, &mut self.ready)?;
        }
        Ok(())
    }

    fn collect(&mut self) -> Result<Images, String> {
        let mut out = std::mem::take(&mut self.ready);
        if let Some(session) = &self.session {
            session.take(self.depth, &mut out)?;
        }
        Ok(out)
    }

    fn skip(&mut self, kind: u8) -> bool {
        if self.kind != Kind::Hevc {
            return false;
        }
        if (16..=23).contains(&kind) {
            self.skipping = !self.started && kind == 21;
        } else if !self.started {
            return true;
        }
        self.started = true;
        self.skipping && (kind == 8 || kind == 9)
    }

    pub fn feed(&mut self, bytes: &[u8], index: usize) -> Result<Images, String> {
        let mut found = Sets::default();
        let mut payload = Vec::with_capacity(bytes.len() + 16);
        let mut first = None;
        for nal in split(bytes, self.length_size) {
            let Some(kind) = self.kind.nal_type(nal) else {
                continue;
            };
            if let Some(rank) = self.kind.parameter_rank(kind) {
                found[rank].push(nal.to_vec());
                continue;
            }
            if self.kind.picture(kind) && first.is_none() {
                first = Some(kind);
            }
            let size = u32::try_from(nal.len())
                .map_err(|_| "a NAL unit is too large for VideoToolbox".to_owned())?;
            payload.extend_from_slice(&size.to_be_bytes());
            payload.extend_from_slice(nal);
        }
        self.learn(found);
        let Some(kind) = first else {
            return self.collect();
        };
        if self.skip(kind) {
            return self.collect();
        }
        self.prepare()?;
        if let (Some(session), Some(format)) = (&self.session, &self.format) {
            objc2::rc::autoreleasepool(|_| session.submit(format, &payload, index))?;
        }
        self.collect()
    }

    pub fn finish(&mut self) -> Result<Images, String> {
        if let Some(session) = &self.session {
            session.wait()?;
        }
        self.collect()
    }
}
