#![allow(clippy::disallowed_methods)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::thread;

use image::{Rgba, RgbaImage};
use kimoyo::{BudgetFormat, ImageTarget, MaxResolution, SizeBudget, Transcode, VideoCodec};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn noisy_jpeg(dir: &Path, width: u32, height: u32) -> PathBuf {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) >> 7;
        Rgba([(x * 3 + n) as u8, ((y * 5) ^ n) as u8, (n * 7) as u8, 255])
    });
    let path = dir.join("noisy.jpg");
    image::DynamicImage::ImageRgba8(image)
        .to_rgb8()
        .save(&path)
        .unwrap();
    path
}

fn transparent_png(dir: &Path) -> PathBuf {
    let image = RgbaImage::from_fn(64, 48, |x, y| Rgba([x as u8 * 4, y as u8 * 5, 90, 128]));
    let path = dir.join("alpha.png");
    image.save(&path).unwrap();
    path
}

#[test]
fn run_goes_through_the_registry() {
    let data = kimoyo::run(
        "video-info",
        &[OsString::from(fixture("tiny-h264-aac.mp4"))],
    )
    .unwrap();
    assert_eq!(data["video_codec"], "H.264 / AVC");
    let error = kimoyo::run("no-such-tool", &[]).unwrap_err();
    assert!(error.to_string().contains("no tool called"), "{error:#}");
}

#[test]
fn image_info_reports_size_alpha_and_gps() {
    let dir = tempfile::tempdir().unwrap();
    let png = transparent_png(dir.path());
    let info = kimoyo::image_info(&png).unwrap();
    assert_eq!((info.width, info.height), (64, 48));
    assert_eq!(info.format, "png");
    assert!(info.has_alpha);
    assert!(!info.animated);
    assert!(!info.has_gps_exif);
    assert_eq!(info.bytes, std::fs::metadata(&png).unwrap().len());
    let avif = kimoyo::image_info(fixture("quad.avif")).unwrap();
    assert_eq!(avif.format, "avif");
}

#[test]
fn video_and_audio_info_are_typed() {
    let video = kimoyo::video_info(fixture("tiny-h264-aac.mp4")).unwrap();
    assert!(video.width > 0 && video.height > 0);
    assert!(video.duration_s > 0.0);
    assert!(video.fps.unwrap_or(0.0) > 0.0);
    assert_eq!(video.video_codec.as_deref(), Some("H.264 / AVC"));
    let audio = video.audio.unwrap();
    assert!(audio.codec.contains("AAC"), "{}", audio.codec);
    assert!(audio.sample_rate.unwrap_or(0) > 0);
    let sound = kimoyo::audio_info(fixture("tiny-aac.m4a")).unwrap();
    assert!(sound.duration_s > 0.0);
    assert!(sound.channels.unwrap_or(0) > 0);
}

#[test]
fn compress_to_size_finds_the_highest_quality_that_fits() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = noisy_jpeg(dir.path(), 400, 300);
    let out = dir.path().join("fit.jpg");
    let result = kimoyo::compress_image_to_size(
        &jpeg,
        &out,
        &SizeBudget {
            max_bytes: 12_000,
            min_quality: 5,
            max_width: Some(200),
            max_height: None,
            format: BudgetFormat::Keep,
        },
    )
    .unwrap();
    assert!(result.fits);
    assert!(result.bytes <= 12_000);
    assert_eq!((result.width, result.height), (200, 150));
    let quality = result.quality.unwrap();
    assert!(quality >= 5);
    if quality < 100 {
        let bigger = kimoyo::compress_image_to_size(
            &jpeg,
            dir.path().join("bigger.jpg"),
            &SizeBudget {
                max_bytes: 0,
                min_quality: quality + 1,
                max_width: Some(200),
                max_height: None,
                format: BudgetFormat::Keep,
            },
        )
        .unwrap();
        assert!(!bigger.fits);
        assert!(bigger.bytes > 12_000);
    }
}

#[test]
fn image_operations_write_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let png = transparent_png(dir.path());
    let optimized = kimoyo::optimize_image_lossless(&png, dir.path().join("opt.png")).unwrap();
    assert!(optimized.bytes_after <= optimized.bytes_before);
    let webp =
        kimoyo::convert_image(&png, dir.path().join("a.webp"), ImageTarget::Webp, None).unwrap();
    assert_eq!(kimoyo::image_info(&webp.output).unwrap().format, "webp");
    let avif = kimoyo::convert_image(&png, dir.path().join("a.avif"), ImageTarget::Avif, Some(40))
        .unwrap();
    assert_eq!(kimoyo::image_info(&avif.output).unwrap().format, "avif");
    let jpeg = noisy_jpeg(dir.path(), 64, 64);
    let clean = kimoyo::strip_image_metadata(&jpeg, dir.path().join("clean.jpg")).unwrap();
    assert!(clean.output.is_file());
}

#[test]
fn transcode_caps_resolution_fps_and_drops_audio() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture("tiny-h264-aac.mp4");
    let before = kimoyo::video_info(&source).unwrap();
    let out = dir.path().join("small.mp4");
    let limit = (before.fps.unwrap() / 2.0).floor().max(1.0);
    kimoyo::transcode_video(
        &source,
        &out,
        &Transcode {
            codec: VideoCodec::H264,
            max_resolution: Some(MaxResolution::P360),
            max_bitrate_kbps: Some(200),
            max_fps: Some(limit),
            remove_audio: true,
        },
    )
    .unwrap();
    let after = kimoyo::video_info(&out).unwrap();
    assert!(after.audio.is_none());
    assert!(after.fps.unwrap() <= limit + 0.01, "{after:?}");
    assert!(after.width.min(after.height) <= 360);
    let av1 = dir.path().join("small.webm");
    kimoyo::transcode_video(
        &source,
        &av1,
        &Transcode {
            codec: VideoCodec::Av1,
            ..Transcode::default()
        },
    )
    .unwrap();
    assert!(
        kimoyo::video_info(&av1)
            .unwrap()
            .video_codec
            .unwrap()
            .contains("AV1")
    );
}

#[test]
fn calls_are_safe_from_many_threads() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = noisy_jpeg(dir.path(), 160, 120);
    let handles: Vec<_> = (0..8)
        .map(|index| {
            let jpeg = jpeg.clone();
            let out = dir.path().join(format!("t{index}.jpg"));
            thread::spawn(move || {
                let info = kimoyo::image_info(&jpeg).unwrap();
                let result = kimoyo::compress_image_to_size(
                    &jpeg,
                    &out,
                    &SizeBudget {
                        max_bytes: 8_000,
                        min_quality: 10,
                        max_width: None,
                        max_height: None,
                        format: BudgetFormat::Jpeg,
                    },
                )
                .unwrap();
                (info.width, result.bytes)
            })
        })
        .collect();
    for handle in handles {
        let (width, bytes) = handle.join().unwrap();
        assert_eq!(width, 160);
        assert!(bytes > 0);
    }
}
