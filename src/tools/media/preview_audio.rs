#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use objc2_audio_toolbox::{
    AudioQueueAllocateBuffer, AudioQueueBufferRef, AudioQueueDispose, AudioQueueEnqueueBuffer,
    AudioQueueGetCurrentTime, AudioQueueNewOutput, AudioQueueRef, AudioQueueSetParameter,
    AudioQueueStart, AudioQueueStop, kAudioQueueParam_Volume,
};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};

const CHANNELS: usize = 2;
const BUFFER_FRAMES: usize = 1024;
const BUFFERS: usize = 3;

pub(super) struct Feed {
    samples: Mutex<VecDeque<f32>>,
    ended: AtomicBool,
    starved: AtomicU32,
}

impl Feed {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            samples: Mutex::new(VecDeque::new()),
            ended: AtomicBool::new(false),
            starved: AtomicU32::new(0),
        })
    }

    pub(super) fn push(&self, block: &[f32]) {
        if let Ok(mut samples) = self.samples.lock() {
            samples.extend(block);
        }
    }

    pub(super) fn buffered_seconds(&self, rate: u32) -> f64 {
        self.samples
            .lock()
            .map_or(0.0, |samples| samples.len() as f64 / CHANNELS as f64)
            / f64::from(rate)
    }

    pub(super) fn finish(&self) {
        self.ended.store(true, Ordering::Relaxed);
    }

    fn fill(&self, out: &mut [f32]) {
        let mut copied = 0;
        if let Ok(mut samples) = self.samples.lock() {
            for slot in out.iter_mut() {
                match samples.pop_front() {
                    Some(sample) => {
                        *slot = sample;
                        copied += 1;
                    }
                    None => break,
                }
            }
        }
        out[copied..].fill(0.0);
        if copied < out.len() && !self.ended.load(Ordering::Relaxed) {
            self.starved.fetch_add(1, Ordering::Relaxed);
        }
    }
}

unsafe extern "C-unwind" fn refill(
    user: *mut c_void,
    queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
) {
    let Some(feed) = (unsafe { user.cast::<Feed>().as_ref() }) else {
        return;
    };
    let Some(buffer) = (unsafe { buffer.as_mut() }) else {
        return;
    };
    let length = buffer.mAudioDataBytesCapacity as usize / std::mem::size_of::<f32>();
    let out =
        unsafe { std::slice::from_raw_parts_mut(buffer.mAudioData.as_ptr().cast::<f32>(), length) };
    feed.fill(out);
    buffer.mAudioDataByteSize = (length * std::mem::size_of::<f32>()) as u32;
    unsafe {
        AudioQueueEnqueueBuffer(queue, buffer, 0, null());
    }
}

pub(super) struct Output {
    queue: AudioQueueRef,
    feed: Arc<Feed>,
    rate: u32,
}

unsafe impl Send for Output {}
unsafe impl Sync for Output {}

fn check(status: i32, what: &str) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(crate::spec::unsupported(format!(
            "the audio output could not {what} (status {status})"
        )))
    }
}

impl Output {
    pub(super) fn start(feed: Arc<Feed>, rate: u32, gain: f32) -> Result<Self> {
        let mut format = AudioStreamBasicDescription {
            mSampleRate: f64::from(rate),
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
            mBytesPerPacket: (CHANNELS * std::mem::size_of::<f32>()) as u32,
            mFramesPerPacket: 1,
            mBytesPerFrame: (CHANNELS * std::mem::size_of::<f32>()) as u32,
            mChannelsPerFrame: CHANNELS as u32,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        let mut queue: AudioQueueRef = null_mut();
        let user = Arc::as_ptr(&feed).cast_mut().cast::<c_void>();
        check(
            unsafe {
                AudioQueueNewOutput(
                    NonNull::from(&mut format),
                    Some(refill),
                    user,
                    None,
                    None,
                    0,
                    NonNull::from(&mut queue),
                )
            },
            "open",
        )?;
        let output = Self { queue, feed, rate };
        let bytes = (BUFFER_FRAMES * CHANNELS * std::mem::size_of::<f32>()) as u32;
        for _ in 0..BUFFERS {
            let mut buffer: AudioQueueBufferRef = null_mut();
            check(
                unsafe { AudioQueueAllocateBuffer(queue, bytes, NonNull::from(&mut buffer)) },
                "allocate a buffer",
            )?;
            unsafe { refill(user, queue, buffer) };
        }
        output.set_gain(gain);
        check(unsafe { AudioQueueStart(queue, null()) }, "start")?;
        Ok(output)
    }

    pub(super) fn set_gain(&self, gain: f32) {
        unsafe {
            AudioQueueSetParameter(self.queue, kAudioQueueParam_Volume, gain.clamp(0.0, 4.0));
        }
    }

    pub(super) fn played_seconds(&self) -> Option<f64> {
        let mut stamp: AudioTimeStamp = unsafe { std::mem::zeroed() };
        let status =
            unsafe { AudioQueueGetCurrentTime(self.queue, null_mut(), &raw mut stamp, null_mut()) };
        (status == 0 && stamp.mFlags.contains(AudioTimeStampFlags::SampleTimeValid))
            .then(|| stamp.mSampleTime.max(0.0) / f64::from(self.rate))
    }

    pub(super) fn starved(&self) -> u32 {
        self.feed.starved.load(Ordering::Relaxed)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            AudioQueueStop(self.queue, true);
            AudioQueueDispose(self.queue, true);
        }
    }
}
