#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::ptr::{self, NonNull};
use std::sync::Mutex;

use anyhow::{Context as _, Result, anyhow};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMFormatDescription, CMSampleBuffer, CMTime, CMVideoCodecType,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
    CMVideoFormatDescriptionGetHEVCParameterSetAtIndex, kCMTimeInvalid,
    kCMVideoCodecType_AppleProRes422, kCMVideoCodecType_AppleProRes422HQ,
    kCMVideoCodecType_AppleProRes422LT, kCMVideoCodecType_AppleProRes422Proxy,
    kCMVideoCodecType_AppleProRes4444, kCMVideoCodecType_H264, kCMVideoCodecType_HEVC,
};
use objc2_core_video::{
    CVAttachmentMode, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVImageBufferColorPrimaries_ITU_R_709_2,
    kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVImageBufferYCbCrMatrixKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty,
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_AverageBitRate,
    kVTCompressionPropertyKey_ColorPrimaries, kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_Quality, kVTCompressionPropertyKey_RealTime,
    kVTCompressionPropertyKey_TransferFunction, kVTCompressionPropertyKey_YCbCrMatrix,
    kVTProfileLevel_H264_High_AutoLevel, kVTProfileLevel_HEVC_Main_AutoLevel,
    kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
};

use super::h264::{GOP_SECONDS, Picture, Segment, Settings, encoded_size};
use super::out_codec::{Codec, ProRes};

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

struct Session {
    compressor: CFRetained<VTCompressionSession>,
    sink: Box<Mutex<Sink>>,
    width: usize,
    height: usize,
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
        let sink = Box::new(Mutex::new(Sink::new(codec)));
        let require: &CFType = CFBoolean::new(true);
        let specification = (codec == Codec::H264).then(|| {
            CFDictionary::<CFString, CFType>::from_slices(
                &[unsafe { kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder }],
                &[require],
            )
        });
        let mut raw: *mut VTCompressionSession = ptr::null_mut();
        let status = unsafe {
            VTCompressionSession::create(
                None,
                i32::try_from(width)?,
                i32::try_from(height)?,
                codec_type(codec),
                specification.as_deref().map(CFDictionary::as_opaque),
                None,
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
        let session = Self {
            compressor,
            sink,
            width,
            height,
            timescale: 90_000,
            ticks: 90_000.0 / fps,
            frame: 0,
        };
        if !codec.is_prores() {
            session.configure_rate(settings, fps)?;
        }
        for (key, value) in [
            (
                unsafe { kVTCompressionPropertyKey_ColorPrimaries },
                unsafe { kCVImageBufferColorPrimaries_ITU_R_709_2 },
            ),
            (
                unsafe { kVTCompressionPropertyKey_TransferFunction },
                unsafe { kCVImageBufferTransferFunction_ITU_R_709_2 },
            ),
            (unsafe { kVTCompressionPropertyKey_YCbCrMatrix }, unsafe {
                kCVImageBufferYCbCrMatrix_ITU_R_709_2
            }),
        ] {
            session.set(key, value)?;
        }
        check(
            unsafe { session.compressor.prepare_to_encode_frames() },
            "prepare to encode",
        )?;
        Ok(session)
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
        let profile = if settings.codec == Codec::Hevc {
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

    fn set(&self, key: &CFString, value: &CFType) -> Result<()> {
        let status = unsafe { VTSessionSetProperty(&self.compressor, key, Some(value)) };
        check(status, "accept its settings")
    }

    fn push(&mut self, picture: &Picture) -> Result<()> {
        let mut raw = ptr::null_mut();
        let status = unsafe {
            CVPixelBufferCreate(
                None,
                self.width,
                self.height,
                kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                None,
                NonNull::from(&mut raw),
            )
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
            for (row, source) in picture.y.chunks_exact(width).take(height).enumerate() {
                let target =
                    unsafe { std::slice::from_raw_parts_mut(luma.add(row * luma_stride), width) };
                target.copy_from_slice(source);
            }
            let half = width / 2;
            for (row, (u, v)) in picture
                .u
                .chunks_exact(half)
                .zip(picture.v.chunks_exact(half))
                .take(height / 2)
                .enumerate()
            {
                let target = unsafe {
                    std::slice::from_raw_parts_mut(chroma.add(row * chroma_stride), width)
                };
                for ((pair, &u), &v) in target.as_chunks_mut::<2>().0.iter_mut().zip(u).zip(v) {
                    pair[0] = u;
                    pair[1] = v;
                }
            }
        }
        unsafe { CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) };
        if !filled {
            return Err(anyhow!("the hardware encoder gave a frame with no memory"));
        }
        for (key, value) in [
            (unsafe { kCVImageBufferColorPrimariesKey }, unsafe {
                kCVImageBufferColorPrimaries_ITU_R_709_2
            }),
            (unsafe { kCVImageBufferTransferFunctionKey }, unsafe {
                kCVImageBufferTransferFunction_ITU_R_709_2
            }),
            (unsafe { kCVImageBufferYCbCrMatrixKey }, unsafe {
                kCVImageBufferYCbCrMatrix_ITU_R_709_2
            }),
        ] {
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
        let picture = shape(picture)?.scaled(width, height)?;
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
