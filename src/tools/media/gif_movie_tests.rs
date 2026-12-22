use std::path::{Path, PathBuf};

use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};
use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::spec::validate;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const FRAMES: u32 = 12;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn shade(index: u32) -> Rgba<u8> {
    let level = (index * 255 / (FRAMES - 1)) as u8;
    Rgba([level, 255 - level, 128, 255])
}

fn animated(dir: &Path, delays_ms: &[u32]) -> PathBuf {
    let path = dir.join("clip.gif");
    let file = std::fs::File::create(&path).unwrap();
    let mut encoder = GifEncoder::new(file);
    encoder.set_repeat(Repeat::Infinite).unwrap();
    for (index, delay) in delays_ms.iter().enumerate() {
        let index = index as u32;
        let mut picture = RgbaImage::from_pixel(WIDTH, HEIGHT, shade(index));
        for y in 0..8 {
            for x in 0..8 {
                picture.put_pixel(index * 4 + x, 20 + y, Rgba([255, 255, 255, 255]));
            }
        }
        encoder
            .encode_frame(Frame::from_parts(
                picture,
                0,
                0,
                Delay::from_numer_denom_ms(*delay, 1),
            ))
            .unwrap();
    }
    drop(encoder);
    path
}

#[test]
fn an_animated_gif_reads_as_a_video_with_its_frame_timing() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated(dir.path(), &[100; FRAMES as usize]);
    let movie = super::super::demux::open(&gif).unwrap();
    assert_eq!(movie.container, Some("GIF"));
    let track = &movie.tracks[0];
    assert_eq!(
        (track.width, track.height),
        (f64::from(WIDTH), f64::from(HEIGHT))
    );
    assert_eq!(track.samples.len(), FRAMES as usize);
    assert!(
        track
            .samples
            .iter()
            .all(|sample| sample.duration == 10 && sample.sync)
    );
    let inspected = ok("video-inspector", json!({ "input": gif }));
    assert!((inspected.data["duration"].as_f64().unwrap() - 1.2).abs() < 1e-6);
}

#[test]
fn zero_and_tiny_delays_play_at_ten_frames_a_second() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated(dir.path(), &[0, 10, 20, 50]);
    let movie = super::super::demux::open(&gif).unwrap();
    let durations: Vec<u32> = movie.tracks[0]
        .samples
        .iter()
        .map(|sample| sample.duration)
        .collect();
    assert_eq!(durations, [10, 10, 2, 5]);
}

#[test]
fn video_tools_take_an_animated_gif() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated(dir.path(), &[100; FRAMES as usize]);
    let mp4 = dir.path().join("clip.mp4");
    ok(
        "video-converter",
        json!({ "input": gif, "format": "mp4", "output": mp4 }),
    );
    let converted = ok("video-inspector", json!({ "input": mp4 }));
    assert_eq!(converted.data["tracks"][0]["width"], json!(WIDTH));
    assert!((converted.data["duration"].as_f64().unwrap() - 1.2).abs() < 0.05);
    let frames = dir.path().join("frames");
    ok(
        "video-frames",
        json!({ "input": gif, "at": ["0.55"], "format": "png", "output": frames }),
    );
    let still = std::fs::read_dir(&frames)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .next()
        .unwrap();
    let still = image::open(still).unwrap().to_rgb8();
    let expected = shade(5);
    let seen = still.get_pixel(40, 4).0;
    for channel in 0..3 {
        assert!(
            seen[channel].abs_diff(expected.0[channel]) <= 3,
            "{seen:?} {expected:?}"
        );
    }
    let trimmed = dir.path().join("trimmed.mp4");
    ok(
        "video-trim",
        json!({ "input": gif, "start": 0.3, "end": 0.9, "upright": true, "output": trimmed }),
    );
    let trimmed = ok("video-inspector", json!({ "input": trimmed }));
    assert!((trimmed.data["duration"].as_f64().unwrap() - 0.6).abs() < 0.05);
}
