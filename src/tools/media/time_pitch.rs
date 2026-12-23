#![allow(unsafe_code)]

use std::path::Path;
use std::ptr::NonNull;

use anyhow::{Context, Result, anyhow, bail};
use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderAudioMixOutput, AVAssetReaderStatus, AVAssetTrack,
    AVAudioTimePitchAlgorithmSpectral, AVMediaTypeAudio, AVMutableComposition, AVURLAsset,
};
use objc2_core_media::{CMTime, CMTimeFlags, CMTimeRange, kCMPersistentTrackID_Invalid};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSString, NSURL};

use super::timeline_sound::Format;

const LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");

fn time(value: i64, rate: u32) -> CMTime {
    CMTime {
        value,
        timescale: rate as i32,
        flags: CMTimeFlags::Valid,
        epoch: 0,
    }
}

fn described(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

fn settings(format: Format) -> objc2::rc::Retained<NSDictionary<NSString, AnyObject>> {
    let keys = [
        "AVFormatIDKey",
        "AVSampleRateKey",
        "AVNumberOfChannelsKey",
        "AVLinearPCMBitDepthKey",
        "AVLinearPCMIsFloatKey",
        "AVLinearPCMIsBigEndianKey",
        "AVLinearPCMIsNonInterleaved",
    ]
    .map(NSString::from_str);
    let values = [
        NSNumber::new_u32(LINEAR_PCM),
        NSNumber::new_u32(format.rate),
        NSNumber::new_u32(format.channels as u32),
        NSNumber::new_u32(32),
        NSNumber::new_bool(true),
        NSNumber::new_bool(false),
        NSNumber::new_bool(false),
    ];
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<&AnyObject> = values.iter().map(|value| -> &AnyObject { value }).collect();
    NSDictionary::from_slices(&keys, &values)
}

pub(super) fn stretch(
    wav: &Path,
    speed: f64,
    format: Format,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<u64> {
    autoreleasepool(|_| read(wav, speed, format, sink))
}

fn read(
    wav: &Path,
    speed: f64,
    format: Format,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<u64> {
    let audio = unsafe { AVMediaTypeAudio }.context("AVFoundation has no audio media type")?;
    let spectral = unsafe { AVAudioTimePitchAlgorithmSpectral }
        .context("AVFoundation has no spectral time pitch algorithm")?;
    let url = NSURL::from_file_path(wav).context("the decoded sound has no file URL")?;
    let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
    #[allow(deprecated)]
    let tracks = unsafe { asset.tracksWithMediaType(audio) };
    let track = tracks
        .firstObject()
        .context("AVFoundation found no sound in the decoded audio")?;
    let range = unsafe { track.timeRange() };
    let composition = unsafe { AVMutableComposition::composition() };
    let scaled = unsafe {
        composition
            .addMutableTrackWithMediaType_preferredTrackID(audio, kCMPersistentTrackID_Invalid)
    }
    .context("AVFoundation could not add a sound track")?;
    unsafe { scaled.insertTimeRange_ofTrack_atTime_error(range, &track, time(0, format.rate)) }
        .map_err(|error| {
            anyhow!(
                "AVFoundation could not insert the sound: {}",
                described(&error)
            )
        })?;
    let seconds = range.duration.value as f64 / f64::from(range.duration.timescale);
    let target = time(
        (seconds / speed * f64::from(format.rate)).round() as i64,
        format.rate,
    );
    unsafe {
        scaled.scaleTimeRange_toDuration(
            CMTimeRange {
                start: time(0, format.rate),
                duration: range.duration,
            },
            target,
        );
    }
    let reader =
        unsafe { AVAssetReader::assetReaderWithAsset_error(&composition) }.map_err(|error| {
            anyhow!(
                "AVFoundation could not read the sound: {}",
                described(&error)
            )
        })?;
    let track: &AVAssetTrack = &scaled;
    let inputs = NSArray::from_slice(&[track]);
    let output = unsafe {
        AVAssetReaderAudioMixOutput::assetReaderAudioMixOutputWithAudioTracks_audioSettings(
            &inputs,
            Some(&settings(format)),
        )
    };
    unsafe {
        output.setAudioTimePitchAlgorithm(spectral);
        reader.addOutput(&output);
    }
    if !unsafe { reader.startReading() } {
        let reason = unsafe { reader.error() }.map_or_else(String::new, |error| described(&error));
        bail!("AVFoundation could not start reading the sound: {reason}");
    }
    let mut frames = 0;
    let mut samples: Vec<f32> = Vec::new();
    while let Some(sample) = unsafe { output.copyNextSampleBuffer() } {
        let Some(block) = (unsafe { sample.data_buffer() }) else {
            continue;
        };
        let length = unsafe { block.data_length() };
        samples.clear();
        samples.resize(length / 4, 0.0);
        let status = unsafe {
            block.copy_data_bytes(0, length, NonNull::from(samples.as_mut_slice()).cast())
        };
        if status != 0 {
            bail!("AVFoundation could not copy the stretched sound ({status})");
        }
        frames += (samples.len() / 2) as u64;
        sink(&samples)?;
    }
    if unsafe { reader.status() } != AVAssetReaderStatus::Completed {
        let reason = unsafe { reader.error() }.map_or_else(String::new, |error| described(&error));
        bail!("AVFoundation stopped reading the stretched sound: {reason}");
    }
    Ok(frames)
}
