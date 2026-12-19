#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::ptr::{self, NonNull};
use std::sync::Mutex;

use anyhow::{Context as _, Result, anyhow};
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_media::{
    CMFormatDescription, CMSampleBuffer, CMTime, CMVideoCodecType,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
    CMVideoFormatDescriptionGetHEVCParameterSetAtIndex, kCMTimeInvalid,
    kCMVideoCodecType_AppleProRes422, kCMVideoCodecType_AppleProRes422HQ,
    kCMVideoCodecType_AppleProRes422LT, kCMVideoCodecType_AppleProRes422Proxy,
    kCMVideoCodecType_AppleProRes4444, kCMVideoCodecType_H264, kCMVideoCodecType_HEVC,
};
use objc2_core_video::{
    CVAttachmentMode, CVColorPrimariesGetStringForIntegerCodePoint, CVPixelBuffer,
    CVPixelBufferCreate, CVPixelBufferPool,
    CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    CVTransferFunctionGetStringForIntegerCodePoint, CVYCbCrMatrixGetStringForIntegerCodePoint,
    kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunctionKey,
    kCVImageBufferYCbCrMatrixKey, kCVPixelBufferHeightKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelBufferPoolMaximumBufferAgeKey, kCVPixelBufferPoolMinimumBufferCountKey,
    kCVPixelBufferWidthKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
    kCVPixelFormatType_422YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty,
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_AverageBitRate,
    kVTCompressionPropertyKey_ColorPrimaries, kVTCompressionPropertyKey_ContentLightLevelInfo,
    kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MasteringDisplayColorVolume,
    kVTCompressionPropertyKey_MaxFrameDelayCount,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_Quality, kVTCompressionPropertyKey_RealTime,
    kVTCompressionPropertyKey_TransferFunction, kVTCompressionPropertyKey_YCbCrMatrix,
    kVTProfileLevel_H264_High_AutoLevel, kVTProfileLevel_HEVC_Main_AutoLevel,
    kVTProfileLevel_HEVC_Main10_AutoLevel,
    kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
};

use super::h264::{GOP_SECONDS, Picture, Segment, Settings, Signal, encoded_size};
use super::out_codec::{Codec, ProRes};
use super::picture_format::HdrMetadata;
use super::wide_ops::Planar as _;
use super::wide_picture::{Subsampling, WidePicture};

struct Sink {
    codec: Codec,
    frames: VecDeque<Vec<u8>>,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    failure: Option<String>,
}

impl Sink {
    const fn new(codec: Codec) -> Self {
        Self {
            codec,
            frames: VecDeque::new(),
            vps: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
            failure: None,
        }
    }
}

const fn codec_type(codec: Codec) -> CMVideoCodecType {
    match codec {
        Codec::H264 => kCMVideoCodecType_H264,
        Codec::Hevc => kCMVideoCodecType_HEVC,
        Codec::ProRes(ProRes::Proxy) => kCMVideoCodecType_AppleProRes422Proxy,
        Codec::ProRes(ProRes::Lt) => kCMVideoCodecType_AppleProRes422LT,
        Codec::ProRes(ProRes::Standard) => kCMVideoCodecType_AppleProRes422,
        Codec::ProRes(ProRes::Hq) => kCMVideoCodecType_AppleProRes422HQ,
        Codec::ProRes(ProRes::Full) => kCMVideoCodecType_AppleProRes4444,
    }
}

pub(super) const UNTAGGED: Signal = Signal {
    primaries: 2,
    transfer: 2,
    matrix: 2,
    full_range: false,
};

type Tag = (&'static CFString, &'static CFString, CFRetained<CFString>);

fn code(value: u8) -> c_int {
    if value == 2 { 1 } else { c_int::from(value) }
}

fn tags(signal: Signal) -> Vec<Tag> {
    let mut tags = Vec::new();
    if let Some(name) = CVColorPrimariesGetStringForIntegerCodePoint(code(signal.primaries)) {
        tags.push((
            unsafe { kVTCompressionPropertyKey_ColorPrimaries },
            unsafe { kCVImageBufferColorPrimariesKey },
            name,
        ));
    }
    if let Some(name) = CVTransferFunctionGetStringForIntegerCodePoint(code(signal.transfer)) {
        tags.push((
            unsafe { kVTCompressionPropertyKey_TransferFunction },
            unsafe { kCVImageBufferTransferFunctionKey },
            name,
        ));
    }
    if let Some(name) = CVYCbCrMatrixGetStringForIntegerCodePoint(code(signal.matrix)) {
        tags.push((
            unsafe { kVTCompressionPropertyKey_YCbCrMatrix },
            unsafe { kCVImageBufferYCbCrMatrixKey },
            name,
        ));
    }
    tags
}

fn pixel_format(settings: &Settings) -> Result<u32> {
    let full = settings.signal.full_range;
    match (settings.depth, settings.codec.subsampling()) {
        (8, _) => Ok(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange),
        (10, _) if settings.codec == Codec::H264 => {
            Err(anyhow!("VideoToolbox writes H.264 at 8 bits only"))
        }
        (10, Subsampling::Yuv420) if full => Ok(kCVPixelFormatType_420YpCbCr10BiPlanarFullRange),
        (10, Subsampling::Yuv420) => Ok(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        (10, Subsampling::Yuv422) if full => Ok(kCVPixelFormatType_422YpCbCr10BiPlanarFullRange),
        (10, Subsampling::Yuv422) => Ok(kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange),
        (10, Subsampling::Yuv444) if full => Ok(kCVPixelFormatType_444YpCbCr10BiPlanarFullRange),
        (10, Subsampling::Yuv444) => Ok(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange),
        (depth, _) => Err(anyhow!(
            "internal error: VideoToolbox was asked for {depth}-bit video"
        )),
    }
}

trait Raster {
    unsafe fn fill(&self, size: (usize, usize), luma: (*mut u8, usize), chroma: (*mut u8, usize));
}

impl Raster for Picture {
    unsafe fn fill(
        &self,
        (width, height): (usize, usize),
        (luma, luma_stride): (*mut u8, usize),
        (chroma, chroma_stride): (*mut u8, usize),
    ) {
        for (row, source) in self.y.chunks_exact(width).take(height).enumerate() {
            let target =
                unsafe { std::slice::from_raw_parts_mut(luma.add(row * luma_stride), width) };
            target.copy_from_slice(source);
        }
        let half = width / 2;
        for (row, (u, v)) in self
            .u
            .chunks_exact(half)
            .zip(self.v.chunks_exact(half))
            .take(height / 2)
            .enumerate()
        {
            let target =
                unsafe { std::slice::from_raw_parts_mut(chroma.add(row * chroma_stride), width) };
            for ((pair, &u), &v) in target.as_chunks_mut::<2>().0.iter_mut().zip(u).zip(v) {
                pair[0] = u;
                pair[1] = v;
            }
        }
    }
}

impl Raster for WidePicture {
    unsafe fn fill(
        &self,
        (width, height): (usize, usize),
        (luma, luma_stride): (*mut u8, usize),
        (chroma, chroma_stride): (*mut u8, usize),
    ) {
        let shift = 16 - u32::from(self.depth);
        for (row, source) in self.y.chunks_exact(width).take(height).enumerate() {
            let target =
                unsafe { std::slice::from_raw_parts_mut(luma.add(row * luma_stride), width * 2) };
            for (pair, &sample) in target.as_chunks_mut::<2>().0.iter_mut().zip(source) {
                *pair = (sample << shift).to_le_bytes();
            }
        }
        let (chroma_width, chroma_height) = self.subsampling.chroma(width, height);
        for (row, (u, v)) in self
            .u
            .chunks_exact(chroma_width)
            .zip(self.v.chunks_exact(chroma_width))
            .take(chroma_height)
            .enumerate()
        {
            let target = unsafe {
                std::slice::from_raw_parts_mut(chroma.add(row * chroma_stride), chroma_width * 4)
            };
            for ((quad, &u), &v) in target.as_chunks_mut::<4>().0.iter_mut().zip(u).zip(v) {
                let ([u0, u1], [v0, v1]) = ((u << shift).to_le_bytes(), (v << shift).to_le_bytes());
                *quad = [u0, u1, v0, v1];
            }
        }
    }
}

struct Session {
    compressor: CFRetained<VTCompressionSession>,
    sink: Box<Mutex<Sink>>,
    pool: Option<CFRetained<CVPixelBufferPool>>,
    width: usize,
    height: usize,
    format: u32,
    tags: Vec<Tag>,
    timescale: i32,
    ticks: f64,
    frame: i64,
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { self.compressor.invalidate() };
    }
}

pub fn quality(qp: u8) -> f32 {
    match qp {
        0..=18 => 0.75,
        19..=22 => 0.65,
        23..=26 => 0.60,
        _ => 0.50,
    }
}

pub fn available(width: usize, height: usize) -> bool {
    let (width, height) = encoded_size(width, height);
    let settings = Settings {
        width,
        height,
        qp: 26,
        bitrate: 0,
        preset: super::h264_encoder::Preset::Balanced,
        fps: 30.0,
        hardware: true,
        codec: Codec::H264,
        depth: 8,
        signal: UNTAGGED,
        hdr_metadata: HdrMetadata::default(),
    };
    Session::open(&settings).is_ok()
}

pub fn support(codec: Codec, width: usize, height: usize) -> Result<()> {
    let (width, height) = encoded_size(width, height);
    let settings = Settings {
        width,
        height,
        qp: 26,
        bitrate: 0,
        preset: super::h264_encoder::Preset::Balanced,
        fps: 30.0,
        hardware: false,
        codec,
        depth: 8,
        signal: UNTAGGED,
        hdr_metadata: HdrMetadata::default(),
    };
    Session::open(&settings).map(drop)
}

unsafe extern "C-unwind" fn delivered(
    sink: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    _flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    let sink = unsafe { &*sink.cast::<Mutex<Sink>>() };
    let Ok(mut sink) = sink.lock() else {
        return;
    };
    if status != 0 {
        sink.failure
            .get_or_insert_with(|| format!("the hardware encoder failed with status {status}"));
        return;
    }
    let Some(sample) = (unsafe { sample.as_ref() }) else {
        sink.failure
            .get_or_insert_with(|| "the hardware encoder dropped a frame".to_owned());
        return;
    };
    if let Err(error) = unsafe { collect(sample, &mut sink) } {
        sink.failure.get_or_insert(error);
    }
}

unsafe fn collect(sample: &CMSampleBuffer, sink: &mut Sink) -> Result<(), String> {
    let block = unsafe { sample.data_buffer() }.ok_or("the hardware encoder returned no data")?;
    let length = unsafe { block.data_length() };
    let mut bytes = vec![0u8; length];
    let status =
        unsafe { block.copy_data_bytes(0, length, NonNull::from(bytes.as_mut_slice()).cast()) };
    if status != 0 {
        return Err(format!("could not read an encoded frame (status {status})"));
    }
    if sink.sps.is_empty() && !sink.codec.is_prores() {
        let description = unsafe { sample.format_description() }
            .ok_or("the hardware encoder returned no parameter sets")?;
        if sink.codec == Codec::Hevc {
            let mut count = 0usize;
            unsafe { parameter_set(&description, true, 0, Some(&mut count)) }?;
            for index in 0..count {
                let set = unsafe { parameter_set(&description, true, index, None) }?;
                match set.first().map(|head| (head >> 1) & 0x3f) {
                    Some(32) => sink.vps = set,
                    Some(33) => sink.sps = set,
                    Some(34) => sink.pps = set,
                    _ => {}
                }
            }
            if sink.vps.is_empty() || sink.sps.is_empty() || sink.pps.is_empty() {
                return Err("the HEVC encoder returned incomplete parameter sets".to_owned());
            }
        } else {
            sink.sps = unsafe { parameter_set(&description, false, 0, None) }?;
            sink.pps = unsafe { parameter_set(&description, false, 1, None) }?;
        }
    }
    sink.frames.push_back(bytes);
    Ok(())
}

unsafe fn parameter_set(
    description: &CMFormatDescription,
    hevc: bool,
    index: usize,
    count: Option<&mut usize>,
) -> Result<Vec<u8>, String> {
    let mut start: *const u8 = ptr::null();
    let mut size = 0usize;
    let count = count.map_or(ptr::null_mut(), ptr::from_mut);
    let status = unsafe {
        if hevc {
            CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(
                description,
                index,
                &raw mut start,
                &raw mut size,
                count,
                ptr::null_mut(),
            )
        } else {
            CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                description,
                index,
                &raw mut start,
                &raw mut size,
                count,
                ptr::null_mut(),
            )
        }
    };
    if status != 0 || start.is_null() {
        return Err(format!(
            "could not read parameter set {index} (status {status})"
        ));
    }
    Ok(unsafe { std::slice::from_raw_parts(start, size) }.to_vec())
}

fn source_attributes(
    format: u32,
    width: usize,
    height: usize,
) -> Result<CFRetained<CFDictionary<CFString, CFType>>> {
    let keys: [&CFString; 3] = unsafe {
        [
            kCVPixelBufferPixelFormatTypeKey,
            kCVPixelBufferWidthKey,
            kCVPixelBufferHeightKey,
        ]
    };
    let values: [&CFType; 3] = [
        &CFNumber::new_i64(i64::from(format)),
        &CFNumber::new_i64(i64::try_from(width)?),
        &CFNumber::new_i64(i64::try_from(height)?),
    ];
    Ok(CFDictionary::from_slices(&keys, &values))
}

fn check(status: i32, what: &str) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(anyhow!(
            "the hardware encoder could not {what} (status {status})"
        ))
    }
}

impl Session {
    fn open(settings: &Settings) -> Result<Self> {
        let (width, height) = encoded_size(settings.width, settings.height);
        let codec = settings.codec;
        let format = pixel_format(settings)?;
        let sink = Box::new(Mutex::new(Sink::new(codec)));
        let require: &CFType = CFBoolean::new(true);
        let specification = (codec == Codec::H264).then(|| {
            CFDictionary::<CFString, CFType>::from_slices(
                &[unsafe { kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder }],
                &[require],
            )
        });
        let source = (codec.is_prores() && std::env::var_os("KIMOYO_PRORES_POOL").is_some())
            .then(|| source_attributes(format, width, height))
            .transpose()?;
        let mut raw: *mut VTCompressionSession = ptr::null_mut();
        let status = unsafe {
            VTCompressionSession::create(
                None,
                i32::try_from(width)?,
                i32::try_from(height)?,
                codec_type(codec),
                specification.as_deref().map(CFDictionary::as_opaque),
                source.as_deref().map(CFDictionary::as_opaque),
                None,
                Some(delivered),
                ptr::from_ref::<Mutex<Sink>>(&sink).cast_mut().cast(),
                NonNull::from(&mut raw),
            )
        };
        check(status, "start")?;
        let compressor = NonNull::new(raw)
            .map(|raw| unsafe { CFRetained::from_raw(raw) })
            .ok_or_else(|| anyhow!("the hardware encoder could not start"))?;
        let fps = settings.fps.clamp(1.0, 240.0);
        let mut session = Self {
            compressor,
            sink,
            pool: None,
            width,
            height,
            format,
            tags: tags(settings.signal),
            timescale: 90_000,
            ticks: 90_000.0 / fps,
            frame: 0,
        };
        if codec.is_prores() {
            session.bound_prores()?;
        } else {
            session.configure_rate(settings, fps)?;
        }
        for (key, _, value) in &session.tags {
            session.set(key, value)?;
        }
        if codec != Codec::H264 {
            session.describe_hdr(settings.hdr_metadata)?;
        }
        check(
            unsafe { session.compressor.prepare_to_encode_frames() },
            "prepare to encode",
        )?;
        if codec.is_prores() {
            session.pool = session.source_pool()?;
        }
        Ok(session)
    }

    fn bound_prores(&self) -> Result<()> {
        if let Some(delay) = std::env::var("KIMOYO_PRORES_DELAY")
            .ok()
            .and_then(|raw| raw.parse::<i32>().ok())
        {
            self.set(
                unsafe { kVTCompressionPropertyKey_MaxFrameDelayCount },
                &CFNumber::new_i32(delay),
            )?;
        }
        Ok(())
    }

    fn source_pool(&self) -> Result<Option<CFRetained<CVPixelBufferPool>>> {
        let Some(count) = std::env::var("KIMOYO_PRORES_POOL")
            .ok()
            .and_then(|raw| raw.parse::<i32>().ok())
        else {
            return Ok(None);
        };
        let Some(attributes) =
            unsafe { self.compressor.pixel_buffer_pool() }.and_then(|pool| pool.pixel_buffer_attributes())
        else {
            return Ok(None);
        };
        let keys: [&CFString; 2] = unsafe {
            [
                kCVPixelBufferPoolMinimumBufferCountKey,
                kCVPixelBufferPoolMaximumBufferAgeKey,
            ]
        };
        let values: [&CFType; 2] = [&CFNumber::new_i32(count), &CFNumber::new_f64(1.0)];
        let options = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
        let mut raw: *mut CVPixelBufferPool = ptr::null_mut();
        check(
            unsafe {
                CVPixelBufferPool::create(
                    None,
                    Some(options.as_opaque()),
                    Some(&attributes),
                    NonNull::from(&mut raw),
                )
            },
            "allocate a frame pool",
        )?;
        Ok(NonNull::new(raw).map(|raw| unsafe { CFRetained::from_raw(raw) }))
    }

    fn configure_rate(&self, settings: &Settings, fps: f64) -> Result<()> {
        let keyint = (fps * GOP_SECONDS).round().clamp(1.0, 600.0) as i32;
        self.set(
            unsafe { kVTCompressionPropertyKey_RealTime },
            CFBoolean::new(false),
        )?;
        self.set(
            unsafe { kVTCompressionPropertyKey_AllowFrameReordering },
            CFBoolean::new(false),
        )?;
        let profile = if settings.codec == Codec::Hevc && settings.depth > 8 {
            unsafe { kVTProfileLevel_HEVC_Main10_AutoLevel }
        } else if settings.codec == Codec::Hevc {
            unsafe { kVTProfileLevel_HEVC_Main_AutoLevel }
        } else {
            unsafe { kVTProfileLevel_H264_High_AutoLevel }
        };
        self.set(unsafe { kVTCompressionPropertyKey_ProfileLevel }, profile)?;
        self.set(
            unsafe { kVTCompressionPropertyKey_MaxKeyFrameInterval },
            &CFNumber::new_i32(keyint),
        )?;
        self.set(
            unsafe { kVTCompressionPropertyKey_ExpectedFrameRate },
            &CFNumber::new_f64(fps),
        )?;
        if settings.bitrate > 0 {
            self.set(
                unsafe { kVTCompressionPropertyKey_AverageBitRate },
                &CFNumber::new_i64(i64::from(settings.bitrate)),
            )?;
        } else {
            self.set(
                unsafe { kVTCompressionPropertyKey_Quality },
                &CFNumber::new_f32(quality(settings.qp)),
            )?;
        }
        Ok(())
    }

    fn describe_hdr(&self, hdr: HdrMetadata) -> Result<()> {
        if let Some(mastering) = hdr.mastering {
            self.set(
                unsafe { kVTCompressionPropertyKey_MasteringDisplayColorVolume },
                &CFData::from_bytes(&mastering.st2086()),
            )?;
        }
        if let Some(light) = hdr.light {
            self.set(
                unsafe { kVTCompressionPropertyKey_ContentLightLevelInfo },
                &CFData::from_bytes(&light.bytes()),
            )?;
        }
        Ok(())
    }

    fn set(&self, key: &CFString, value: &CFType) -> Result<()> {
        let status = unsafe { VTSessionSetProperty(&self.compressor, key, Some(value)) };
        check(status, "accept its settings")
    }

    fn push(&mut self, picture: &impl Raster) -> Result<()> {
        let mut raw: *mut CVPixelBuffer = ptr::null_mut();
        let status = match &self.pool {
            Some(pool) => unsafe {
                CVPixelBufferPool::create_pixel_buffer(None, pool, NonNull::from(&mut raw))
            },
            None => unsafe {
                CVPixelBufferCreate(
                    None,
                    self.width,
                    self.height,
                    self.format,
                    None,
                    NonNull::from(&mut raw),
                )
            },
        };
        check(status, "allocate a frame")?;
        let buffer = NonNull::new(raw)
            .map(|raw| unsafe { CFRetained::from_raw(raw) })
            .ok_or_else(|| anyhow!("the hardware encoder could not allocate a frame"))?;
        check(
            unsafe { CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) },
            "lock a frame",
        )?;
        let (width, height) = (self.width, self.height);
        let luma = CVPixelBufferGetBaseAddressOfPlane(&buffer, 0).cast::<u8>();
        let luma_stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, 0);
        let chroma = CVPixelBufferGetBaseAddressOfPlane(&buffer, 1).cast::<u8>();
        let chroma_stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, 1);
        let filled = !luma.is_null() && !chroma.is_null();
        if filled {
            unsafe {
                picture.fill(
                    (width, height),
                    (luma, luma_stride),
                    (chroma, chroma_stride),
                );
            }
        }
        unsafe { CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) };
        if !filled {
            return Err(anyhow!("the hardware encoder gave a frame with no memory"));
        }
        for (_, key, value) in &self.tags {
            unsafe { buffer.set_attachment(key, value, CVAttachmentMode::ShouldPropagate) };
        }
        let time = unsafe {
            CMTime::new(
                (self.frame as f64 * self.ticks).round() as i64,
                self.timescale,
            )
        };
        self.frame += 1;
        let status = unsafe {
            self.compressor.encode_frame(
                &buffer,
                time,
                kCMTimeInvalid,
                None,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        check(status, "encode a frame")
    }

    fn complete(&self) -> Result<()> {
        check(
            unsafe { self.compressor.complete_frames(kCMTimeInvalid) },
            "finish encoding",
        )
    }

    fn sink(&self) -> Result<std::sync::MutexGuard<'_, Sink>> {
        let mut sink = self
            .sink
            .lock()
            .map_err(|_| anyhow!("the hardware encoder stopped unexpectedly"))?;
        match sink.failure.take() {
            Some(failure) => Err(anyhow!(failure)),
            None => Ok(sink),
        }
    }

    fn take(&self) -> Result<Vec<Vec<u8>>> {
        Ok(self.sink()?.frames.drain(..).collect())
    }
}

fn length_prefixed(frame: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = frame;
    std::iter::from_fn(move || {
        let (head, tail) = rest.split_first_chunk::<4>()?;
        let size = u32::from_be_bytes(*head) as usize;
        let nal = tail.get(..size)?;
        rest = &tail[size..];
        Some(nal)
    })
}

fn picture_nal(codec: Codec, nal: &[u8]) -> Option<bool> {
    let head = *nal.first()?;
    if codec == Codec::Hevc {
        let kind = (head >> 1) & 0x3f;
        (kind < 32).then_some((16..=21).contains(&kind))
    } else {
        let kind = head & 0x1f;
        (kind == 1 || kind == 5).then_some(kind == 5)
    }
}

fn write_nals(codec: Codec, frame: &[u8], out: &mut impl std::io::Write) -> Result<(u32, bool)> {
    let mut bytes = 0u32;
    let mut key = false;
    for nal in length_prefixed(frame) {
        let Some(sync) = picture_nal(codec, nal) else {
            continue;
        };
        key |= sync;
        let size = u32::try_from(nal.len())?;
        out.write_all(&size.to_be_bytes())?;
        out.write_all(nal)?;
        bytes += 4 + size;
    }
    Ok((bytes, key))
}

fn write_frames(
    frames: Vec<Vec<u8>>,
    pending: &mut VecDeque<usize>,
    segment: &mut Segment,
    out: &mut impl std::io::Write,
) -> Result<()> {
    for frame in frames {
        let index = pending.pop_front().ok_or_else(|| {
            anyhow!("internal error: the hardware encoder returned an extra picture")
        })?;
        let (bytes, key) = if segment.codec.is_prores() {
            out.write_all(&frame)?;
            (u32::try_from(frame.len())?, true)
        } else {
            write_nals(segment.codec, &frame, out)?
        };
        if bytes == 0 {
            return Err(anyhow!(
                "internal error: the hardware encoder returned an empty picture"
            ));
        }
        segment.samples.push((bytes, key, index));
    }
    Ok(())
}

pub fn encode_pictures(
    next: &mut dyn FnMut() -> Result<Option<(usize, Picture)>>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
) -> Result<Segment> {
    encode(next, settings, part, &|picture, (width, height)| {
        shape(picture)?.scaled(width, height)
    })
}

pub fn encode_wide(
    next: &mut dyn FnMut() -> Result<Option<(usize, WidePicture)>>,
    settings: &Settings,
    part: &Path,
) -> Result<Segment> {
    encode(next, settings, part, &|picture, (width, height)| {
        picture.scaled(width, height)
    })
}

fn encode<P: Raster>(
    next: &mut dyn FnMut() -> Result<Option<(usize, P)>>,
    settings: &Settings,
    part: &Path,
    prepare: &dyn Fn(P, (usize, usize)) -> Result<P>,
) -> Result<Segment> {
    let mut session = Session::open(settings)?;
    let (width, height) = (session.width, session.height);
    if let Some(parent) = part
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let mut out = BufWriter::with_capacity(
        1 << 20,
        File::create(part).with_context(|| format!("failed to create {}", part.display()))?,
    );
    let mut segment = Segment {
        part: part.to_path_buf(),
        samples: Vec::new(),
        codec: settings.codec,
        vps: Vec::new(),
        sps: Vec::new(),
        pps: Vec::new(),
    };
    let mut pending = VecDeque::new();
    while let Some((index, picture)) = next()? {
        let picture = prepare(picture, (width, height))?;
        pending.push_back(index);
        session.push(&picture)?;
        write_frames(session.take()?, &mut pending, &mut segment, &mut out)?;
    }
    session.complete()?;
    write_frames(session.take()?, &mut pending, &mut segment, &mut out)?;
    if !pending.is_empty() {
        return Err(anyhow!(
            "internal error: the hardware encoder returned no picture for {} frame(s)",
            pending.len()
        ));
    }
    let sink = session.sink()?;
    segment.vps.clone_from(&sink.vps);
    segment.sps.clone_from(&sink.sps);
    segment.pps.clone_from(&sink.pps);
    drop(sink);
    out.flush()?;
    Ok(segment)
}
