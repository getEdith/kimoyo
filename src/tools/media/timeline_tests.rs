use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::h264::Picture;
use super::super::linear::{self, LinearCanvas};
use super::super::mp4::Sample;
use super::super::timeline_sound::envelope;
use super::super::wide_picture::{Image as Frame, Subsampling};
use super::{
    Drawn, Layer, Placement, Plan, Rect, Scaling, Sound, Surface, chunks, overlap, paint, place,
    prepared, reduced, shifted,
};
use crate::output::Output;
use crate::spec::validate;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    if let Some(plan) = map.get("plan").filter(|plan| plan.is_object()) {
        let text = Value::String(plan.to_string());
        map.insert("plan".to_owned(), text);
    }
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap_or_else(|error| panic!("{name}: {error:#}"))
}

fn error(args: Value) -> String {
    format!("{:#}", run("timeline-render", args).unwrap_err())
}

fn picture(path: &Path, width: u32, height: u32, color: [u8; 3]) -> PathBuf {
    image::RgbImage::from_pixel(width, height, image::Rgb(color))
        .save(path)
        .unwrap();
    path.to_path_buf()
}

fn tone(path: &Path, seconds: f64) -> PathBuf {
    let rate = 44_100u32;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for index in 0..(seconds * f64::from(rate)) as usize {
        let value = (std::f64::consts::TAU * 440.0 * index as f64 / f64::from(rate)).sin() * 0.5;
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
    path.to_path_buf()
}

fn sound(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

fn rms(samples: &[f32]) -> f64 {
    (samples
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / samples.len().max(1) as f64)
        .sqrt()
}

fn canvas(width: u32, height: u32) -> Value {
    json!({ "width": width, "height": height, "fps": { "num": 10, "den": 1 } })
}

fn pixel(path: &Path, x: u32, y: u32) -> [u8; 3] {
    image::open(path).unwrap().to_rgb8().get_pixel(x, y).0
}

fn close(actual: [u8; 3], expected: [u8; 3]) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, b)| (i16::from(*a) - i16::from(b)).abs() <= 12)
}

const RECT: Rect = Rect {
    x: 10,
    y: 20,
    width: 100,
    height: 50,
};

#[test]
fn fit_letterboxes_inside_the_rect() {
    assert_eq!(
        place((200, 200), RECT, Scaling::Fit),
        Placement {
            scaled: (50, 50),
            crop: (0, 0, 200, 200),
            at: (34, 20),
        }
    );
}

#[test]
fn fill_covers_the_rect_and_crops_the_middle() {
    assert_eq!(
        place((200, 200), RECT, Scaling::Fill),
        Placement {
            scaled: (100, 50),
            crop: (0, 50, 200, 100),
            at: (10, 20),
        }
    );
}

#[test]
fn fill_of_an_extreme_aspect_crops_before_scaling() {
    let rect = Rect {
        x: 0,
        y: 0,
        width: 2,
        height: 2000,
    };
    assert_eq!(
        place((4000, 2), rect, Scaling::Fill),
        Placement {
            scaled: (2, 2000),
            crop: (1998, 0, 2, 2),
            at: (0, 0),
        }
    );
}

#[test]
fn frame_rates_are_reduced() {
    assert_eq!(reduced((60_000, 2_002)), (30_000, 1_001));
    assert_eq!(reduced((50, 2)), (25, 1));
    assert_eq!(reduced((24, 1)), (24, 1));
}

#[test]
fn clip_sound_follows_the_first_video_frame() {
    let sound = Sound {
        source: 0,
        start: 1.0,
        from: 0.2,
        duration: Some(2.0),
        gain: 1.0,
        fade_in: 0.0,
        fade_out: 0.0,
        speed: 1.0,
        implicit: true,
        volume: Vec::new(),
        looped: false,
    };
    let later = shifted(&sound, 0.5).unwrap();
    assert!((later.from - 0.7).abs() < 1e-9 && (later.start - 1.0).abs() < 1e-9);
    let earlier = shifted(&sound, -0.5).unwrap();
    assert!(earlier.from.abs() < 1e-9);
    assert!((earlier.start - 1.3).abs() < 1e-9);
    assert!((earlier.duration.unwrap() - 1.7).abs() < 1e-9);
    assert!(shifted(&sound, -3.0).is_none());
    let fast = Sound {
        speed: 2.0,
        ..sound
    };
    let earlier = shifted(&fast, -0.5).unwrap();
    assert!(earlier.from.abs() < 1e-9);
    assert!((earlier.start - 1.15).abs() < 1e-9);
    assert!((earlier.duration.unwrap() - 1.85).abs() < 1e-9);
}

#[test]
fn stretch_scales_to_the_rect_on_even_pixels() {
    let rect = Rect {
        x: -3,
        y: 5,
        width: 31,
        height: 17,
    };
    assert_eq!(
        place((640, 480), rect, Scaling::Stretch),
        Placement {
            scaled: (32, 18),
            crop: (0, 0, 640, 480),
            at: (-4, 4),
        }
    );
}

#[test]
fn paint_clips_layers_that_leave_the_canvas() {
    let solid = |width: usize, height: usize, value: u8| Picture {
        width,
        height,
        y: vec![value; width * height],
        u: vec![128; width.div_ceil(2) * height.div_ceil(2)],
        v: vec![128; width.div_ceil(2) * height.div_ceil(2)],
    };
    let mut canvas = solid(8, 8, 16);
    paint(&mut canvas, &solid(4, 4, 235), (-2, 6), 1.0);
    assert_eq!(canvas.y[6 * 8], 235);
    assert_eq!(canvas.y[6 * 8 + 1], 235);
    assert_eq!(canvas.y[6 * 8 + 2], 16);
    assert_eq!(canvas.y[5 * 8], 16);
    paint(&mut canvas, &solid(2, 2, 116), (4, 0), 0.5);
    assert_eq!(canvas.y[4], 66);
}

#[test]
fn clip_fades_ramp_opacity_over_whole_frames() {
    let plan = Plan::parse(&json!({
        "version": 1,
        "canvas": canvas(16, 16),
        "sources": [{ "id": "a", "path": "a.png", "kind": "image" }],
        "clips": [{ "source": "a", "start": 10, "end": 20, "fade_in": 4, "fade_out": 2, "opacity": 0.5 }],
    }))
    .unwrap()
    .resolve()
    .unwrap();
    let layer = &plan.layers[0];
    let alphas: Vec<f32> = (10..20).map(|frame| layer.alpha(frame)).collect();
    assert_eq!(
        alphas,
        [0.0, 0.125, 0.25, 0.375, 0.5, 0.5, 0.5, 0.5, 0.25, 0.0]
    );
    assert!((layer.source_time(15, (10, 1)) - 0.5).abs() < 1e-9);
    assert_eq!(plan.length, 20);
}

#[test]
fn a_smaller_output_size_shrinks_a_clip_from_its_half_size_copy() {
    let timeline = Plan::parse(&json!({
        "version": 2,
        "canvas": canvas(256, 144),
        "sources": [{ "id": "a", "path": "a.png", "kind": "image" }],
        "clips": [{ "source": "a", "start": 0, "end": 10 }],
    }))
    .unwrap()
    .resolve()
    .unwrap();
    let flat = Picture {
        width: 256,
        height: 144,
        y: vec![128; 256 * 144],
        u: vec![128; 128 * 72],
        v: vec![128; 128 * 72],
    };
    let drawn = |timeline: &super::Timeline| {
        let picture = Frame::Eight(flat.clone());
        prepared(picture, &timeline.layers[0], false, false, Surface::Eight)
            .unwrap()
            .2
    };
    assert!(matches!(drawn(&timeline), Drawn::Placed));
    assert!(matches!(drawn(&timeline.resized((64, 36))), Drawn::Framed));
}

#[test]
fn sound_envelopes_fade_in_and_out() {
    let sound = Sound {
        source: 0,
        start: 0.0,
        from: 0.0,
        duration: Some(4.0),
        gain: 0.5,
        fade_in: 1.0,
        fade_out: 2.0,
        speed: 1.0,
        implicit: false,
        volume: Vec::new(),
        looped: false,
    };
    assert!((envelope(&sound, 0.5, Some(4.0)) - 0.25).abs() < 1e-6);
    assert!((envelope(&sound, 1.5, Some(4.0)) - 0.5).abs() < 1e-6);
    assert!((envelope(&sound, 3.0, Some(4.0)) - 0.25).abs() < 1e-6);
}

#[test]
fn plans_are_checked_before_rendering() {
    let source = json!([{ "id": "a", "path": "a.png", "kind": "image" }, { "id": "v", "path": "v.mp4", "kind": "video" }]);
    let cases = [
        (
            json!({ "version": 3, "canvas": canvas(16, 16), "sources": source }),
            "version",
        ),
        (
            json!({ "version": 1, "canvas": canvas(15, 16), "sources": source }),
            "even",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source }),
            "empty",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "b", "start": 0, "end": 1 }] }),
            "no source has the id `b`",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "a", "start": 3, "end": 3 }] }),
            "after `start`",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "v", "start": 0, "end": 5, "speed": 2 }] }),
            "set `mute`",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "a", "start": 0, "end": 5, "zoom": 2 }] }),
            "unknown field `zoom`",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "a", "start": 0 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "has no sound",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "v", "start": 0, "speed": 2 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "`speed` needs `plan.version` 2",
        ),
        (
            json!({ "version": 2, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "v", "start": 0, "speed": 40 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "`speed` must be from",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "a", "start": 0, "end": 5, "fade_in": u64::MAX, "fade_out": 1 }] }),
            "fit inside the clip",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "a", "start": 0, "end": 5, "rect": { "x": i64::MAX, "y": 0, "width": 4, "height": 4 } }] }),
            "within",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "v", "start": 0, "duration": 1e15 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "at most",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "v", "start": 9 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "before the timeline",
        ),
        (
            json!({ "version": 1, "canvas": canvas(16, 16), "sources": source, "audio": [{ "source": "v", "start": 0, "fade_out": 1 }], "clips": [{ "source": "a", "start": 0, "end": 5 }] }),
            "needs `duration`",
        ),
    ];
    for (plan, expected) in cases {
        let message = format!(
            "{:#}",
            Plan::parse(&plan).and_then(Plan::resolve).unwrap_err()
        );
        assert!(message.contains(expected), "{message}");
    }
    let whole = 1u32 << 31;
    let exact = Plan::parse(&json!({
        "version": 1,
        "canvas": { "width": 16, "height": 16, "fps": { "num": whole, "den": whole }, "frames": 2 },
        "sources": source,
    }))
    .and_then(Plan::resolve)
    .unwrap();
    assert_eq!(exact.rate, (1, 1));
    let message = error(json!({
        "plan": { "version": 1, "canvas": canvas(16, 16), "sources": source, "clips": [{ "source": "a", "start": 0, "end": 5 }] },
        "mode": "frames",
        "frames": ["7"],
    }));
    assert!(message.contains("past the end"), "{message}");
}

#[test]
fn frames_layer_later_clips_over_earlier_ones() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(&dir.path().join("red.png"), 40, 40, [220, 30, 30]);
    let blue = picture(&dir.path().join("blue.png"), 20, 20, [30, 30, 220]);
    let out = dir.path().join("stills");
    let report = ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 64, "height": 48, "fps": { "num": 10, "den": 1 }, "background": "#00ff00" },
                "sources": [
                    { "id": "red", "path": red, "kind": "image" },
                    { "id": "blue", "path": blue, "kind": "image" },
                ],
                "clips": [
                    { "source": "red", "start": 0, "end": 10, "fit": "fit" },
                    { "source": "blue", "start": 5, "end": 10, "fit": "stretch", "rect": { "x": 0, "y": 0, "width": 32, "height": 24 } },
                ],
            },
            "mode": "frames",
            "frames": ["2", "7"],
            "output": out,
        }),
    );
    assert_eq!(report.data["frames"], json!([2, 7]));
    let early = out.join("frame-000002.png");
    let late = out.join("frame-000007.png");
    assert!(
        close(pixel(&early, 2, 24), [0, 255, 0]),
        "{:?}",
        pixel(&early, 2, 24)
    );
    assert!(close(pixel(&early, 32, 24), [220, 30, 30]));
    assert!(close(pixel(&late, 10, 10), [30, 30, 220]));
    assert!(close(pixel(&late, 50, 40), [220, 30, 30]));
    std::fs::remove_file(&early).unwrap();
    let message = error(json!({
        "plan": {
            "version": 1,
            "canvas": { "width": 64, "height": 48, "fps": { "num": 10, "den": 1 } },
            "sources": [{ "id": "red", "path": red, "kind": "image" }],
            "clips": [{ "source": "red", "start": 0, "end": 10 }],
        },
        "mode": "frames",
        "frames": ["2", "7"],
        "output": out,
    }));
    assert!(message.contains("already exists"), "{message}");
    assert!(!early.exists());
}

#[test]
fn video_mode_renders_video_clips_at_a_fractional_rate_with_mixed_sound() {
    let dir = tempfile::tempdir().unwrap();
    let still = picture(&dir.path().join("still.png"), 96, 64, [40, 160, 220]);
    let source = dir.path().join("source.mp4");
    ok(
        "images-to-video",
        json!({ "input": [still], "seconds": 2, "width": 96, "height": 64, "fps": 10, "output": source }),
    );
    let music = tone(&dir.path().join("tone.wav"), 3.0);
    let out = dir.path().join("timeline.mp4");
    let report = ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 96, "height": 64, "fps": { "num": 30000, "den": 1001 } },
                "sources": [
                    { "id": "clip", "path": source, "kind": "video" },
                    { "id": "music", "path": music, "kind": "audio" },
                ],
                "clips": [{ "source": "clip", "start": 0, "end": 30, "in": 0.5, "fit": "fill" }],
                "audio": [{ "source": "music", "start": 15, "duration": 2.0, "gain_db": -6, "fade_out": 0.2 }],
            },
            "output": out,
        }),
    );
    assert_eq!(report.data["frames"], json!(30));
    assert_eq!(report.data["audio"], json!(true));
    assert_eq!(report.data["sha256"].as_str().unwrap().len(), 64);
    let inspected = ok("video-inspector", json!({ "input": out })).data;
    let video = inspected["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["type"] == "video")
        .unwrap()
        .clone();
    assert_eq!(video["frames"], json!(30));
    assert_eq!(video["frame_rate_num"], json!(30000));
    assert_eq!(video["frame_rate_den"], json!(1001));
    assert_eq!(video["width"], json!(96));
    let frames = dir.path().join("frames");
    ok(
        "video-frames",
        json!({ "input": out, "at": ["0.5"], "format": "png", "output": frames }),
    );
    let shot = std::fs::read_dir(&frames)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        close(pixel(&shot, 48, 32), [40, 160, 220]),
        "{:?}",
        pixel(&shot, 48, 32)
    );
    let (rate, channels, samples) = sound(&out);
    assert_eq!((rate, channels), (48_000, 2));
    let at = |seconds: f64| (seconds * 48_000.0) as usize * 2;
    assert!(rms(&samples[at(0.0)..at(0.4)]) < 0.01);
    assert!(rms(&samples[at(0.6)..at(0.75)]) > 0.1);
}

#[test]
fn audio_mode_mixes_only_the_sound_for_a_frame_range() {
    let dir = tempfile::tempdir().unwrap();
    let music = tone(&dir.path().join("tone.wav"), 2.0);
    let out = dir.path().join("mix.wav");
    let plan = dir.path().join("plan.json");
    std::fs::write(
        &plan,
        json!({
            "version": 1,
            "canvas": { "width": 16, "height": 16, "fps": { "num": 10, "den": 1 }, "frames": 30 },
            "sources": [{ "id": "music", "path": music, "kind": "audio" }],
            "audio": [{ "source": "music", "start": 10, "in": 0.5, "duration": 1.0, "fade_in": 0.25 }],
        })
        .to_string(),
    )
    .unwrap();
    let report = ok(
        "timeline-render",
        json!({
            "plan_file": plan,
            "mode": "audio",
            "start_frame": 5,
            "end_frame": 25,
            "output": out,
        }),
    );
    assert_eq!(report.data["samples"], json!(96_000));
    let (rate, channels, samples) = sound(&out);
    assert_eq!((rate, channels, samples.len()), (48_000, 2, 192_000));
    let at = |seconds: f64| (seconds * 48_000.0) as usize * 2;
    assert!(rms(&samples[at(0.0)..at(0.5)]) < 0.001);
    assert!(rms(&samples[at(0.5)..at(0.6)]) < rms(&samples[at(1.0)..at(1.4)]));
    assert!(rms(&samples[at(1.0)..at(1.4)]) > 0.3);
    assert!(rms(&samples[at(1.55)..at(2.0)]) < 0.001);
}

fn video_track(path: &Path) -> Value {
    ok("video-inspector", json!({ "input": path })).data["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["type"] == "video")
        .unwrap()
        .clone()
}

fn still_at(video: &Path, seconds: &str, folder: &Path) -> [u8; 3] {
    ok(
        "video-frames",
        json!({ "input": video, "at": [seconds], "format": "png", "output": folder }),
    );
    let shot = std::fs::read_dir(folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let colour = pixel(&shot, 32, 24);
    std::fs::remove_file(shot).unwrap();
    colour
}

#[test]
fn long_timelines_render_in_parallel_segments_that_join_seamlessly() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(&dir.path().join("red.png"), 64, 48, [220, 30, 30]);
    let blue = picture(&dir.path().join("blue.png"), 64, 48, [30, 30, 220]);
    let out = dir.path().join("long.mp4");
    let report = ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 64, "height": 48, "fps": { "num": 10, "den": 1 } },
                "sources": [
                    { "id": "red", "path": red, "kind": "image" },
                    { "id": "blue", "path": blue, "kind": "image" },
                ],
                "clips": [
                    { "source": "red", "start": 0, "end": 30 },
                    { "source": "blue", "start": 30, "end": 60 },
                ],
            },
            "output": out,
        }),
    );
    assert!(
        report.data["segments"].as_u64().unwrap() > 1,
        "{}",
        report.data
    );
    let video = video_track(&out);
    assert_eq!(video["frames"], json!(60));
    assert_eq!(video["constant_frame_rate"], json!(true));
    assert_eq!(
        (
            video["frame_rate_num"].clone(),
            video["frame_rate_den"].clone()
        ),
        (json!(10), json!(1))
    );
    let stills = dir.path().join("stills");
    for (at, red) in [
        ("0.05", true),
        ("2.05", true),
        ("2.95", true),
        ("3.05", false),
        ("4.05", false),
        ("5.95", false),
    ] {
        let [r, _, b] = still_at(&out, at, &stills);
        assert_eq!(i16::from(r) - i16::from(b) > 100, red, "{at}: {:?}", [r, b]);
        assert_eq!(
            i16::from(b) - i16::from(r) > 100,
            !red,
            "{at}: {:?}",
            [r, b]
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn hevc_renders_into_mov_through_videotoolbox() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(&dir.path().join("red.png"), 64, 48, [220, 30, 30]);
    let out = dir.path().join("card.mov");
    let report = ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 128, "height": 96, "fps": { "num": 25, "den": 1 } },
                "sources": [{ "id": "red", "path": red, "kind": "image" }],
                "clips": [{ "source": "red", "start": 0, "end": 25 }],
            },
            "codec": "hevc",
            "output": out,
        }),
    );
    assert!(
        report.data["video_codec"]
            .as_str()
            .unwrap()
            .starts_with("HEVC")
    );
    assert_eq!(report.data["container"], json!("mov"));
    let video = video_track(&out);
    assert_eq!(video["frames"], json!(25));
    assert!(video["codec"].as_str().unwrap().contains("hvc1"), "{video}");
}

#[test]
fn segments_split_frames_and_count_overlapping_video_layers() {
    let frames: Vec<u64> = (0..100).collect();
    let pieces = chunks(&frames, 8, 20);
    assert_eq!(pieces.len(), 5);
    assert_eq!(pieces.iter().map(|piece| piece.len()).sum::<usize>(), 100);
    assert_eq!(chunks(&frames, 8, 500).len(), 1);
    let layer = |start, end| Layer {
        source: 0,
        start,
        end,
        from: 0.0,
        clock: 0.0,
        speed: 1.0,
        fit: Scaling::Fit,
        rect: Rect {
            x: 0,
            y: 0,
            width: 16,
            height: 16,
        },
        opacity: 1.0,
        effects: None,
        fade_in: 0,
        fade_out: 0,
    };
    let (a, b, c) = (layer(0, 10), layer(5, 20), layer(10, 30));
    assert_eq!(overlap(&[&a, &b, &c]), 2);
    assert_eq!(overlap(&[&a]), 1);
    assert_eq!(overlap(&[]), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn prores_goes_into_a_mov_inside_a_folder_named_like_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(&dir.path().join("red.png"), 64, 48, [220, 30, 30]);
    let folder = dir.path().join("renders.mp4");
    std::fs::create_dir(&folder).unwrap();
    let report = ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 64, "height": 48, "fps": { "num": 25, "den": 1 } },
                "sources": [{ "id": "red", "path": red, "kind": "image" }],
                "clips": [{ "source": "red", "start": 0, "end": 10 }],
            },
            "codec": "prores",
            "output": format!("{}/", folder.display()),
        }),
    );
    assert_eq!(report.data["container"], json!("mov"));
    let written = Path::new(report.data["files"][0]["path"].as_str().unwrap());
    assert_eq!(written.extension().unwrap(), "mov");
    assert!(
        written.parent().unwrap().ends_with("renders.mp4"),
        "{}",
        written.display()
    );
}

#[test]
fn layers_crop_then_scale_each_plane() {
    let (width, height) = (8usize, 4usize);
    let picture = Picture {
        width,
        height,
        y: (0..width * height)
            .map(|at| if at % width < 4 { 50 } else { 200 })
            .collect(),
        u: (0..4 * 2)
            .map(|at| if at % 4 < 2 { 90 } else { 160 })
            .collect(),
        v: vec![128; 4 * 2],
    };
    let right = super::shaped(
        picture.clone(),
        Placement {
            scaled: (2, 2),
            crop: (4, 0, 4, 4),
            at: (0, 0),
        },
    )
    .unwrap();
    assert_eq!((right.width, right.height), (2, 2));
    assert!(
        right
            .y
            .iter()
            .all(|value| (i16::from(*value) - 200).abs() <= 2),
        "{:?}",
        right.y
    );
    assert!(
        right
            .u
            .iter()
            .all(|value| (i16::from(*value) - 160).abs() <= 2),
        "{:?}",
        right.u
    );
    let whole = super::shaped(
        picture.clone(),
        Placement {
            scaled: (8, 4),
            crop: (0, 0, 8, 4),
            at: (0, 0),
        },
    )
    .unwrap();
    assert_eq!(whole.y, picture.y);
}

#[test]
fn backgrounds_are_srgb_colours_taken_through_the_output_curve() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("dark");
    ok(
        "timeline-render",
        json!({
            "plan": {
                "version": 1,
                "canvas": { "width": 16, "height": 16, "fps": { "num": 10, "den": 1 }, "frames": 1, "background": "#101014" },
                "sources": [],
            },
            "mode": "frames",
            "frames": ["0"],
            "output": out,
        }),
    );
    assert_eq!(pixel(&out.join("frame-000000.png"), 8, 8), [17, 17, 20]);
}

#[test]
fn region_blending_matches_blending_the_whole_canvas() {
    let textured = |width: usize, height: usize, seed: usize| {
        let chroma = width.div_ceil(2) * height.div_ceil(2);
        Picture {
            width,
            height,
            y: (0..width * height)
                .map(|i| (40 + (i * seed) % 170) as u8)
                .collect(),
            u: (0..chroma).map(|i| (100 + (i * 3) % 50) as u8).collect(),
            v: (0..chroma).map(|i| (110 + (i * 7) % 40) as u8).collect(),
        }
    };
    let background = textured(64, 48, 7);
    let base = textured(64, 48, 11);
    let inset = textured(20, 14, 13);
    let decoded = [&base, &inset].map(|picture| Frame::Eight(picture.clone()));
    let layers = [
        painted(&decoded[0], (0, 0), 1.0),
        painted(&decoded[1], (30, 20), 0.6),
    ];
    let region = super::blend_region(
        &background,
        &layers,
        1,
        &[],
        linear::FrameTime {
            frame: 0,
            seconds: 0.0,
        },
        super::ColorSpace::Rec709,
    )
    .unwrap();
    let mut whole = LinearCanvas::blank(64, 48, linear::Output::Rec709);
    whole.load(
        &base,
        linear::Region::covering(0.0, 0.0, 64.0, 48.0, (64, 48)).unwrap(),
    );
    whole.paint_picture(&inset, (30, 20), 0.6);
    let whole = whole.to_picture();
    let worst = |a: &[u8],
                 b: &[u8],
                 width: usize,
                 columns: std::ops::Range<usize>,
                 rows: std::ops::Range<usize>| {
        rows.flat_map(|y| columns.clone().map(move |x| y * width + x))
            .map(|i| a[i].abs_diff(b[i]))
            .max()
            .unwrap()
    };
    assert!(worst(&region.y, &whole.y, 64, 30..50, 20..34) <= 1);
    assert!(worst(&region.u, &whole.u, 32, 15..25, 10..17) <= 1);
    assert!(worst(&region.v, &whole.v, 32, 15..25, 10..17) <= 1);
    let untouched = (0..64 * 48).filter(|&i| {
        let (x, y) = (i % 64, i / 64);
        !(30..50).contains(&x) || !(20..34).contains(&y)
    });
    assert!(untouched.clone().all(|i| region.y[i] == base.y[i]));
}

struct Square;

impl linear::Layer for Square {
    fn bounds(&self, _time: linear::FrameTime) -> Option<linear::Region> {
        linear::Region::covering(10.0, 12.0, 8.0, 6.0, (64, 48))
    }

    fn draw(&self, _time: linear::FrameTime, canvas: &mut LinearCanvas) -> anyhow::Result<()> {
        canvas.rows(12..18, |_, row| {
            for pixel in &mut row[10..18] {
                *pixel = [1.0, 0.0, 0.0, 1.0];
            }
        });
        Ok(())
    }
}

#[test]
fn overlays_blend_only_inside_their_bounds() {
    let flat = |y: u8| Picture {
        width: 64,
        height: 48,
        y: vec![y; 64 * 48],
        u: vec![128; 32 * 24],
        v: vec![128; 32 * 24],
    };
    let background = flat(16);
    let base = flat(120);
    let decoded = Frame::Eight(base.clone());
    let layers = [painted(&decoded, (0, 0), 1.0)];
    let time = linear::FrameTime {
        frame: 0,
        seconds: 0.0,
    };
    let made = super::blend_region(
        &background,
        &layers,
        1,
        &[&Square],
        time,
        super::ColorSpace::Rec709,
    )
    .unwrap();
    let red = [255, 0, 0];
    let inside = super::to_rgb(&made).unwrap();
    assert!(
        close(inside.get_pixel(13, 14).0, red),
        "{:?}",
        inside.get_pixel(13, 14)
    );
    for (index, (&got, &was)) in made.y.iter().zip(&base.y).enumerate() {
        let (x, y) = (index % 64, index / 64);
        if !(10..18).contains(&x) || !(12..18).contains(&y) {
            assert_eq!(got, was, "({x}, {y})");
        }
    }
}

fn picture_and_music_plan(dir: &Path) -> Value {
    let still = picture(&dir.join("still.png"), 64, 48, [200, 120, 40]);
    let music = tone(&dir.join("tone.wav"), 3.0);
    json!({
        "version": 1,
        "canvas": { "width": 64, "height": 48, "fps": { "num": 10, "den": 1 } },
        "sources": [
            { "id": "still", "path": still, "kind": "image" },
            { "id": "music", "path": music, "kind": "audio" },
        ],
        "clips": [{ "source": "still", "start": 0, "end": 30 }],
        "audio": [{ "source": "music", "start": 2, "in": 0.25, "duration": 2.0, "gain_db": -6, "fade_in": 0.3, "fade_out": 0.4 }],
    })
}

#[test]
fn video_progress_is_one_stream_that_never_goes_back() {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    use crate::progress::{Notify, Reporter, scope};

    let dir = tempfile::tempdir().unwrap();
    let plan = picture_and_music_plan(dir.path());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let notify: Notify = Arc::new(move |done, total, _| sink.lock().unwrap().push((done, total)));
    let reporter = Reporter::new(Arc::new(AtomicBool::new(false)), Some(notify));
    let report = scope(reporter, || {
        ok(
            "timeline-render",
            json!({ "plan": plan, "output": dir.path().join("progress.mp4") }),
        )
    });
    assert_eq!(report.data["audio"], json!(true));
    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty());
    assert!(
        seen.iter().all(|(_, total)| *total == Some(30.0)),
        "{seen:?}"
    );
    assert!(
        seen.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "{seen:?}"
    );
    assert_eq!(seen.last().unwrap().0, 30.0);
}

#[test]
fn video_mode_mixes_the_same_sound_as_audio_mode() {
    let dir = tempfile::tempdir().unwrap();
    let plan = picture_and_music_plan(dir.path());
    let video = dir.path().join("mixed.mp4");
    let alone = dir.path().join("mixed.m4a");
    ok("timeline-render", json!({ "plan": plan, "output": video }));
    ok(
        "timeline-render",
        json!({ "plan": plan, "mode": "audio", "output": alone }),
    );
    let (video_rate, video_channels, from_video) = sound(&video);
    let (rate, channels, from_audio) = sound(&alone);
    assert_eq!((video_rate, video_channels), (rate, channels));
    assert!(rms(&from_audio) > 0.05);
    assert_eq!(from_video, from_audio);
}

#[test]
fn silent_plans_never_read_the_sound_bitrate() {
    let dir = tempfile::tempdir().unwrap();
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let render = |plan: &Value, name: &str| {
        let map = json!({ "plan": plan.to_string(), "output": dir.path().join(name) });
        let args = validate(tool.params, map.as_object().cloned().unwrap()).unwrap();
        (tool.run)(&args.with("bitrate", json!(-1)))
    };
    let mut plan = picture_and_music_plan(dir.path());
    assert!(render(&plan, "loud.mp4").is_err());
    plan["audio"] = json!([]);
    let report = render(&plan, "silent.mp4").unwrap();
    assert_eq!(report.data["audio"], json!(false));
}

fn card_with_transitions(version: u32, transitions: Value) -> Value {
    json!({
        "plan": {
            "version": version,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 60 },
            "sources": [],
            "transitions": transitions
        },
        "mode": "frames",
        "frames": ["30"],
        "output": "unused"
    })
}

#[test]
fn transitions_need_plan_version_two() {
    let fade = json!([{ "at": 30, "kind": "fade", "duration": 0.6 }]);
    assert!(error(card_with_transitions(1, fade)).contains("`transitions` needs `plan.version` 2"));
    assert!(error(card_with_transitions(3, json!([]))).contains("must be 1 or 2"));
}

#[test]
fn bad_transitions_in_a_plan_are_refused() {
    let unknown = json!([{ "at": 30, "kind": "fade", "duration": 0.6, "ease": 1 }]);
    assert!(error(card_with_transitions(2, unknown)).contains("unknown field `ease`"));
    let wipe = json!([{ "at": 30, "kind": "wipe", "duration": 0.6 }]);
    assert!(error(card_with_transitions(2, wipe)).contains("unknown variant `wipe`"));
    let late = json!([{ "at": 60, "kind": "zoom", "duration": 0.6 }]);
    assert!(
        error(card_with_transitions(2, late)).contains("transition 0: `at` 60 is past the end")
    );
}

#[test]
fn a_fade_transition_dims_a_card_to_black_at_the_cut() {
    let dir = tempfile::tempdir().unwrap();
    let mut args = card_with_transitions(2, json!([{ "at": 30, "kind": "fade", "duration": 0.6 }]));
    args["plan"]["canvas"]["background"] = json!("#ffffff");
    args["frames"] = json!(["10", "26", "30"]);
    args["output"] = json!(dir.path());
    ok("timeline-render", args);
    let pixel = |frame: u64| {
        image::open(dir.path().join(format!("frame-{frame:06}.png")))
            .unwrap()
            .to_rgb8()
            .get_pixel(5, 5)
            .0
    };
    assert_eq!(pixel(10), [255; 3]);
    assert_eq!(pixel(30), [0; 3]);
    let dimmed = pixel(26)[0];
    assert!(dimmed > 100 && dimmed < 200, "{dimmed}");
}

fn painted(picture: &Frame, at: (i64, i64), alpha: f32) -> super::Painted<'_> {
    super::Painted {
        picture,
        at,
        alpha,
        effects: None,
        display_p3: false,
        through: None,
        reductions: std::sync::Arc::default(),
    }
}

fn blended_by(plan: &Value, surface: Surface) -> usize {
    let timeline = Plan::parse(plan).and_then(Plan::resolve).unwrap();
    let media = super::Media::open(&timeline, None).unwrap();
    linear::blended_pixels(|| {
        super::composite(&timeline, &media, &[0], false, surface, &mut |_, _| Ok(())).unwrap();
    })
}

#[test]
fn a_shrunk_inset_blends_only_its_own_rectangle() {
    let dir = tempfile::tempdir().unwrap();
    let screen = picture(&dir.path().join("screen.png"), 1920, 1080, [60, 90, 140]);
    let camera = picture(&dir.path().join("camera.png"), 1280, 720, [200, 120, 40]);
    let plan = |inset: Value| {
        let mut clips = vec![json!({ "source": "screen", "start": 0, "end": 1, "fit": "fill" })];
        clips.extend(inset.is_object().then_some(inset));
        json!({
            "version": 2,
            "canvas": canvas(1920, 1080),
            "sources": [
                { "id": "screen", "path": screen, "kind": "image" },
                { "id": "camera", "path": camera, "kind": "image" },
            ],
            "clips": clips,
        })
    };
    let inset = |width: u32, height: u32| {
        plan(json!({
            "source": "camera", "start": 0, "end": 1, "fit": "fill",
            "rect": { "x": 1400, "y": 700, "width": width, "height": height },
        }))
    };
    for surface in [
        Surface::Eight,
        Surface::Wide(10, Subsampling::Yuv420),
        Surface::Wide(10, Subsampling::Yuv422),
        Surface::Wide(12, Subsampling::Yuv444),
    ] {
        assert_eq!(blended_by(&plan(Value::Null), surface), 0, "{surface:?}");
        for (width, height) in [(480, 270), (300, 300)] {
            let blended = blended_by(&inset(width, height), surface);
            let own = (width * height) as usize;
            assert!(blended >= own, "{surface:?} blended {blended} of {own}");
            let half_size_copy = 640 * 360;
            assert!(
                blended <= half_size_copy + own * 5 / 2,
                "{surface:?} blended {blended} pixels for an inset of {own}"
            );
        }
    }
}

#[test]
fn a_clip_shrunk_to_the_whole_canvas_skips_the_background_it_hides() {
    let dir = tempfile::tempdir().unwrap();
    let screen = picture(&dir.path().join("screen.png"), 1920, 1080, [60, 90, 140]);
    let tall = picture(&dir.path().join("tall.png"), 1920, 1200, [60, 90, 140]);
    for source in [screen, tall] {
        let half_size_copy = if source.ends_with("tall.png") {
            960 * 600
        } else {
            960 * 540
        };
        let plan = json!({
            "version": 2,
            "canvas": canvas(640, 360),
            "sources": [{ "id": "screen", "path": source, "kind": "image" }],
            "clips": [{ "source": "screen", "start": 0, "end": 1, "fit": "fill" }],
        });
        for surface in [Surface::Eight, Surface::Wide(10, Subsampling::Yuv422)] {
            let blended = blended_by(&plan, surface);
            assert_eq!(blended, half_size_copy + 2 * 640 * 360, "{surface:?}");
        }
    }
}

fn noisy(width: usize, height: usize, seed: usize) -> Picture {
    let chroma = width.div_ceil(2) * height.div_ceil(2);
    let plane = |count: usize, low: usize, span: usize| {
        (0..count)
            .map(|at| (low + (at * seed + at / 7) % span) as u8)
            .collect()
    };
    Picture {
        width,
        height,
        y: plane(width * height, 16, 220),
        u: plane(chroma, 60, 140),
        v: plane(chroma, 50, 150),
    }
}

#[test]
fn frames_prepared_by_the_decoder_paint_the_same_pixels() {
    let plan = json!({
        "version": 2,
        "canvas": canvas(192, 108),
        "sources": [
            { "id": "screen", "path": "screen.mp4", "kind": "video" },
            { "id": "camera", "path": "camera.mp4", "kind": "video" },
        ],
        "clips": [
            { "source": "screen", "start": 0, "end": 1, "fit": "fill" },
            {
                "source": "camera",
                "start": 0,
                "end": 1,
                "fit": "fill",
                "rect": { "x": 100, "y": 50, "width": 64, "height": 36 },
            },
        ],
    });
    let timeline = Plan::parse(&plan).and_then(Plan::resolve).unwrap();
    let time = linear::FrameTime {
        frame: 0,
        seconds: 0.0,
    };
    let color = super::ColorSpace::Rec709;
    for (depth, subsampling) in [
        (10, Subsampling::Yuv420),
        (10, Subsampling::Yuv422),
        (12, Subsampling::Yuv444),
    ] {
        let surface = Surface::Wide(depth, subsampling);
        let background =
            Frame::Eight(super::solid(192, 108, timeline.background)).into_wide(depth, subsampling);
        let ahead = |index: usize| super::Ahead {
            layer: &timeline.layers[index],
            canvas: (192, 108),
            surface,
            base: (index == 0).then(|| std::sync::Arc::new(background.clone())),
            threads: 2,
            reduces: true,
        };
        for (seed, x) in [(13, 100.0), (29, 20.0), (31, 101.5)] {
            let screen = Frame::Eight(noisy(192, 108, seed));
            let camera = Frame::Eight(noisy(160, 90, seed + 4));
            let ready = [
                ahead(0).ready(0, screen.clone()).unwrap(),
                ahead(1).ready(0, camera.clone()).unwrap(),
            ];
            assert!(matches!(ready[0].picture, Frame::Wide(_)));
            let through = Some(linear::Affine::placing(x, 50.0, 64.0, 36.0, (160, 90)));
            let blend = |base: &Frame, inset: &Frame, reductions| {
                let mut layers = [painted(base, (0, 0), 1.0), painted(inset, (0, 0), 1.0)];
                layers[1].through = through;
                layers[1].reductions = reductions;
                super::blend_region(&background, &layers, 1, &[], time, color).unwrap()
            };
            let ours = blend(
                &ready[0].picture,
                &ready[1].picture,
                std::sync::Arc::clone(&ready[1].reductions),
            );
            let theirs = std::thread::scope(|scope| {
                scope
                    .spawn(|| blend(&screen, &camera, std::sync::Arc::default()))
                    .join()
                    .unwrap()
            });
            assert!(
                (ours.y, ours.u, ours.v) == (theirs.y, theirs.u, theirs.v),
                "{surface:?} with the inset at {x}"
            );
        }
    }
}

#[test]
fn handed_over_frames_survive_slow_and_ending_clips() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.mp4");
    super::super::h264_fixture(&clip);
    let render = |fade: bool, speed: f64| {
        let mut screen = json!({
            "source": "screen", "start": 0, "end": 24, "speed": speed, "fit": "fill",
        });
        if fade {
            screen["fade_out"] = json!(1);
        }
        let plan = json!({
            "version": 2,
            "canvas": canvas(192, 108),
            "sources": [
                { "id": "screen", "path": clip, "kind": "video" },
                { "id": "camera", "path": clip, "kind": "video" },
            ],
            "clips": [
                screen,
                {
                    "source": "camera", "start": 3, "end": 30, "fit": "fill",
                    "rect": { "x": 110, "y": 60, "width": 64, "height": 36 },
                },
            ],
        });
        let timeline = Plan::parse(&plan).and_then(Plan::resolve).unwrap();
        let media = super::Media::open(&timeline, None).unwrap();
        let frames: Vec<u64> = (0..30).collect();
        let hdr = [false, false];
        assert_eq!(
            super::always_covered(&timeline, &media, &frames, &hdr),
            !fade
        );
        let mut made = Vec::new();
        let shape = (10, Subsampling::Yuv422);
        super::render_wide(&timeline, &media, &frames, shape, &mut |frame, picture| {
            made.push((frame, picture.y, picture.u, picture.v));
            Ok(())
        })
        .unwrap();
        made
    };
    for speed in [0.4, 1.0, 1.7] {
        let (handed, copied) = (render(false, speed), render(true, speed));
        assert_eq!(handed.len(), 30);
        for (ours, theirs) in handed.iter().zip(&copied).filter(|(ours, _)| ours.0 != 23) {
            assert!(ours == theirs, "frame {} at speed {speed}", ours.0);
        }
    }
}

#[test]
fn a_shrunk_inset_in_its_rectangle_matches_the_whole_canvas() {
    let textured = |width: usize, height: usize| {
        let chroma = width.div_ceil(2) * height.div_ceil(2);
        Picture {
            width,
            height,
            y: (0..width * height)
                .map(|at| (40 + (at * 13) % 170) as u8)
                .collect(),
            u: (0..chroma).map(|at| (100 + (at * 3) % 50) as u8).collect(),
            v: (0..chroma).map(|at| (110 + (at * 7) % 40) as u8).collect(),
        }
    };
    let background = textured(192, 108);
    let inset = Frame::Eight(textured(160, 90));
    let time = linear::FrameTime {
        frame: 0,
        seconds: 0.0,
    };
    for (alpha, scale, x, y) in [
        (0.8, 0.4, 90.3, 40.7),
        (0.8, 0.3, -7.5, 95.2),
        (0.8, 0.2, 170.0, -4.0),
        (0.8, 0.7, 31.4, 12.6),
        (1.0, 0.4, 90.3, 40.7),
        (1.0, 0.4, -7.5, 70.2),
        (1.0, 0.7, 31.4, 12.6),
        (1.0, 1.2, 0.0, 0.0),
    ] {
        let mut layer = painted(&inset, (0, 0), alpha);
        layer.through = Some(linear::Affine::placing(
            x,
            y,
            160.0 * scale,
            90.0 * scale,
            (160, 90),
        ));
        let layers = [layer];
        let color = super::ColorSpace::Rec709;
        let ours = super::blend_region(&background, &layers, 0, &[], time, color).unwrap();
        let mut whole = LinearCanvas::blank(192, 108, linear::Output::Rec709);
        whole.load(&background, linear::Region::whole(192, 108));
        super::compose(&mut whole, &layers, &[], time).unwrap();
        let whole = whole.to_picture();
        let reach = layers[0].reach((192, 108)).unwrap();
        assert_eq!(layers[0].hides((192, 108)).is_some(), alpha >= 1.0);
        for (at, &made) in ours.y.iter().enumerate() {
            let inside = (reach.x..reach.x + reach.width).contains(&(at % 192))
                && (reach.y..reach.y + reach.height).contains(&(at / 192));
            let wanted = if inside {
                whole.y[at]
            } else {
                background.y[at]
            };
            assert_eq!(made, wanted, "{scale} at {x}, {y}, pixel {at}");
        }
    }
}

fn clip_with(version: u32, color: &str, extra: Value) -> Value {
    let mut clip = json!({ "source": "screen", "start": 0, "end": 30 });
    for (key, value) in extra.as_object().unwrap() {
        clip[key] = value.clone();
    }
    json!({
        "plan": {
            "version": version,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 30, "color": color },
            "sources": [{ "id": "screen", "path": "missing.mov", "kind": "video" }],
            "clips": [clip]
        },
        "mode": "frames",
        "frames": ["0"],
        "output": "unused"
    })
}

#[test]
fn clip_effects_and_display_p3_need_plan_version_two() {
    let grade = json!({ "grade": { "exposure": 0.5 } });
    assert!(
        error(clip_with(1, "rec709", grade)).contains("clip 0: `grade` needs `plan.version` 2")
    );
    let crop = json!({ "crop": { "x": 0, "y": 0, "width": 0.5, "height": 0.5 } });
    assert!(error(clip_with(1, "rec709", crop)).contains("clip 0: `crop` needs `plan.version` 2"));
    assert!(
        error(clip_with(1, "display-p3", json!({})))
            .contains("`canvas.color` needs `plan.version` 2")
    );
    assert!(error(clip_with(2, "adobe-rgb", json!({}))).contains("unknown variant `adobe-rgb`"));
}

#[test]
fn bad_clip_effects_in_a_plan_are_refused() {
    let refused = |extra: Value| error(clip_with(2, "rec709", extra));
    assert!(refused(json!({ "grade": { "domain": "bt709" } })).contains("needs mode ffmpeg709"));
    assert!(refused(json!({ "grade": { "tint": 1 } })).contains("unknown field `tint`"));
    assert!(
        refused(json!({ "keyframes": [{ "time": 1 }, { "time": 1 }] })).contains("must increase")
    );
    assert!(
        refused(json!({ "crop": { "x": 0.75, "y": 0, "width": 0.5, "height": 0.5 } }))
            .contains("must stay inside the picture")
    );
    assert!(
        refused(json!({ "background": { "fit": "stretch" } }))
            .contains("unknown variant `stretch`")
    );
}

fn card_with_zooms(version: u32, zooms: Value) -> Value {
    json!({
        "plan": {
            "version": version,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 60 },
            "sources": [],
            "zooms": zooms
        },
        "mode": "frames",
        "frames": ["30"],
        "output": "unused"
    })
}

#[test]
fn zooms_need_plan_version_two() {
    let zoom = json!([{ "start": 10, "end": 50, "scale": 2.0 }]);
    assert!(error(card_with_zooms(1, zoom)).contains("`zooms` needs `plan.version` 2"));
}

#[test]
fn bad_zooms_in_a_plan_are_refused() {
    let cases = [
        (
            json!({ "start": 10, "end": 50, "scale": 2.0, "depth": 2 }),
            "unknown field `depth`",
        ),
        (
            json!({ "start": 50, "end": 50, "scale": 2.0 }),
            "zoom 0: `start` must be before `end`",
        ),
        (
            json!({ "start": 10, "end": 61, "scale": 2.0 }),
            "zoom 0: `end` 61 is past the end",
        ),
        (
            json!({ "start": 10, "end": 50, "scale": 0.5 }),
            "zoom 0: `scale` must be from 1 to 16",
        ),
        (
            json!({ "start": 10, "end": 50, "scale": 2.0, "focus": { "x": 1.5, "y": 0.5 } }),
            "zoom 0: `focus.x` and `focus.y` must be from 0 to 1",
        ),
    ];
    for (zoom, message) in cases {
        let found = error(card_with_zooms(2, json!([zoom])));
        assert!(found.contains(message), "{found}");
    }
}

#[test]
fn a_zoom_magnifies_a_picture_clip_about_its_focus() {
    let dir = tempfile::tempdir().unwrap();
    let picture = dir.path().join("halves.png");
    image::RgbImage::from_fn(64, 36, |x, _| {
        image::Rgb(if x < 32 { [0; 3] } else { [255; 3] })
    })
    .save(&picture)
    .unwrap();
    let stills = dir.path().join("stills");
    let mut args = card_with_zooms(
        2,
        json!([{ "start": 10, "end": 50, "scale": 2.0, "focus": { "x": 0.75, "y": 0.5 } }]),
    );
    args["plan"]["sources"] = json!([{ "id": "halves", "path": picture, "kind": "image" }]);
    args["plan"]["clips"] = json!([{ "source": "halves", "start": 0, "end": 60 }]);
    args["frames"] = json!(["0", "30"]);
    args["output"] = json!(stills);
    ok("timeline-render", args);
    let pixel = |frame: u64, x: u32| {
        image::open(stills.join(format!("frame-{frame:06}.png")))
            .unwrap()
            .to_rgb8()
            .get_pixel(x, 18)
            .0
    };
    assert_eq!(pixel(0, 5), [0; 3]);
    assert_eq!(pixel(0, 40), [255; 3]);
    assert_eq!(pixel(30, 5), [255; 3]);
    assert_eq!(pixel(30, 60), [255; 3]);
}

fn drawn_card(clip: Value, zooms: Value, picture: &image::RgbImage) -> image::RgbImage {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("card.png");
    picture.save(&path).unwrap();
    let mut clip = clip;
    clip["source"] = json!("card");
    clip["start"] = json!(0);
    clip["end"] = json!(60);
    let mut args = card_with_zooms(2, zooms);
    args["plan"]["sources"] = json!([{ "id": "card", "path": path, "kind": "image" }]);
    args["plan"]["clips"] = json!([clip]);
    args["frames"] = json!(["30"]);
    args["output"] = json!(dir.path());
    ok("timeline-render", args);
    image::open(dir.path().join("frame-000030.png"))
        .unwrap()
        .to_rgb8()
}

const HALF_LIGHT: u8 = 179;

fn striped(x: u32) -> image::Rgb<u8> {
    image::Rgb(if x % 4 < 2 { [0; 3] } else { [255; 3] })
}

fn half_light(pixel: image::Rgb<u8>) -> bool {
    pixel.0.iter().all(|code| code.abs_diff(HALF_LIGHT) <= 1)
}

#[test]
fn a_shrunk_clip_mixes_its_half_size_copy_in_linear_light_inside_its_rect() {
    let picture = image::RgbImage::from_fn(96, 32, |x, _| match x {
        32..64 => striped(x),
        _ => image::Rgb([255, 0, 0]),
    });
    let rect = json!({ "x": 8, "y": 8, "width": 8, "height": 8 });
    let crop = json!({ "x": 1.0 / 3.0, "y": 0, "width": 1.0 / 3.0, "height": 1 });
    let filled = json!({ "rect": rect, "fit": "fill" });
    let cropped = json!({ "rect": rect, "crop": crop });
    let keyed = json!({ "rect": rect, "crop": crop, "keyframes": [{ "time": 0, "scale": 1 }] });
    for clip in [filled, cropped, keyed] {
        let frame = drawn_card(clip.clone(), json!([]), &picture);
        let outside = *frame.get_pixel(0, 0);
        for (x, y, pixel) in frame.enumerate_pixels() {
            if (8..16).contains(&x) && (8..16).contains(&y) {
                assert!(half_light(*pixel), "{clip} ({x}, {y}) {pixel:?}");
            } else {
                assert_eq!(*pixel, outside, "{clip} ({x}, {y})");
            }
        }
    }
}

#[test]
fn a_zoom_past_the_switch_reads_the_full_size_picture() {
    let picture = image::RgbImage::from_fn(256, 144, |x, _| striped(x));
    let zoom = |scale: f64| json!([{ "start": 0, "end": 60, "scale": scale }]);
    let small = drawn_card(json!({}), zoom(1.0), &picture);
    assert!(small.pixels().all(|pixel| half_light(*pixel)));
    let large = drawn_card(json!({}), zoom(4.0), &picture);
    assert!(large.pixels().all(|pixel| !half_light(*pixel)));
}

#[test]
fn a_shrunk_clip_background_is_drawn_from_its_half_size_copy() {
    let picture = image::RgbImage::from_fn(256, 144, |x, _| striped(x));
    let clip = json!({
        "rect": { "x": 0, "y": 0, "width": 16, "height": 16 },
        "background": { "fit": "fill", "blur": 0 }
    });
    let frame = drawn_card(clip, json!([]), &picture);
    let shown = frame
        .enumerate_pixels()
        .filter(|(x, y, _)| *x >= 16 && *y >= 16);
    for (x, y, pixel) in shown {
        assert!(half_light(*pixel), "({x}, {y}) {pixel:?}");
    }
}

#[test]
fn cropped_and_resized_hdr_clips_keep_their_10_bit_levels() {
    use super::super::wide_picture::{Subsampling, WidePicture};
    let (width, height) = (640usize, 8usize);
    let level = |x: f64| 64.0 + x * 876.0 / 639.0;
    let ramp: Vec<u16> = (0..height)
        .flat_map(|_| (0..width).map(|x| level(x as f64).round() as u16))
        .collect();
    let chroma = |at: usize| 64 + (at % 320) as u16 * 2;
    let planes = [
        ramp,
        (0..320 * 4).map(chroma).collect(),
        (0..320 * 4).map(chroma).collect(),
    ];
    let picture = WidePicture::new((width, height), 10, Subsampling::Yuv420, planes).unwrap();
    let levels = |plane: &[u16]| {
        plane
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    for (crop, scaled) in [
        ((40, 0, 560, 8), (560, 8)),
        ((0, 0, 640, 8), (960, 12)),
        ((40, 0, 560, 8), (840, 12)),
    ] {
        let placement = Placement {
            scaled,
            crop,
            at: (0, 0),
        };
        let shaped = super::shaped_decoded(Frame::Wide(picture.clone()), placement).unwrap();
        let Frame::Wide(shaped) = shaped else {
            panic!("the picture lost its depth");
        };
        assert_eq!(
            (shaped.width, shaped.height, shaped.depth),
            (scaled.0, scaled.1, 10)
        );
        assert!(
            levels(&shaped.y) > 256,
            "{crop:?}: {} levels",
            levels(&shaped.y)
        );
        assert!(
            levels(&shaped.u) > 256,
            "{crop:?}: {} levels",
            levels(&shaped.u)
        );
        let step = crop.2 as f64 / scaled.0 as f64;
        for x in 4..scaled.0 - 4 {
            let ideal = level(crop.0 as f64 + (x as f64 + 0.5) * step - 0.5);
            let found = f64::from(shaped.y[4 * scaled.0 + x]);
            assert!(
                (found - ideal).abs() <= 1.5,
                "{crop:?} {x}: {found} {ideal}"
            );
        }
    }
}

#[test]
fn resizing_a_10_bit_edge_stays_inside_10_bits() {
    use super::super::wide_picture::{Subsampling, WidePicture};
    let y = (0..64 * 8)
        .map(|at| if at % 64 < 32 { 0 } else { 1023 })
        .collect();
    let picture = WidePicture::new(
        (64, 8),
        10,
        Subsampling::Yuv420,
        [y, vec![512; 128], vec![512; 128]],
    )
    .unwrap();
    let placement = Placement {
        scaled: (96, 12),
        crop: (0, 0, 64, 8),
        at: (0, 0),
    };
    let shaped = super::shaped_decoded(Frame::Wide(picture), placement).unwrap();
    let Frame::Wide(shaped) = shaped else {
        panic!("the picture lost its depth");
    };
    assert!(shaped.y.iter().all(|value| *value <= 1023));
}

const RATE_FRAMES: usize = 90;

fn moving_grain(dir: &Path) -> Value {
    let mut state = 7u32;
    let grain = image::RgbImage::from_fn(320, 180, |x, _| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let level = (state >> 24) as u8 / 2 + (x / 4) as u8;
        image::Rgb([level, level / 2 + 40, 200 - level / 2])
    });
    let path = dir.join("grain.png");
    grain.save(&path).unwrap();
    json!({
        "version": 2,
        "canvas": { "width": 320, "height": 180, "fps": { "num": 30, "den": 1 }, "frames": RATE_FRAMES },
        "sources": [{ "id": "grain", "path": path, "kind": "image" }],
        "clips": [{
            "source": "grain", "start": 0, "end": RATE_FRAMES,
            "keyframes": [
                { "time": 0, "scale": 1.5, "x": -0.2 },
                { "time": 3, "scale": 2.5, "x": 0.2, "rotation": 20 }
            ]
        }]
    })
}

fn with_options(plan: &Value, output: &Path, options: &Value) -> Value {
    let mut args = json!({ "plan": plan, "output": output });
    for (key, value) in options.as_object().unwrap() {
        args[key] = value.clone();
    }
    args
}

fn average_rate_encoders() -> Vec<Value> {
    let mut encoders = vec![json!({ "codec": "h264" })];
    if cfg!(target_os = "macos") {
        encoders.push(json!({ "codec": "hevc" }));
        encoders.push(json!({ "codec": "hevc", "bit_depth": "10" }));
        if super::super::h264::hardware("hardware", 320, 180) {
            encoders.push(json!({ "codec": "h264", "speed": "hardware" }));
        }
    }
    encoders
}

fn video_samples(path: &Path) -> Vec<Sample> {
    super::super::video::open_movie(path)
        .unwrap()
        .tracks
        .into_iter()
        .find(|track| track.coded_size.is_some())
        .unwrap()
        .samples
}

fn luma(path: &Path) -> Vec<Vec<u8>> {
    use super::super::h264::{Clip, Frames};
    let clip = Clip::open(path).unwrap();
    let (jobs, _) = clip.segments(0, (320, 180)).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture.y);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn distance(left: &[u8], right: &[u8]) -> f64 {
    left.iter()
        .zip(right)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / left.len() as f64
}

fn assert_same_order(frames: &[Vec<u8>], expected: &[Vec<u8>], name: &Value) {
    assert_eq!(frames.len(), expected.len(), "{name}");
    for at in 1..expected.len() - 1 {
        let own = distance(&frames[at], &expected[at]);
        assert!(
            own < distance(&frames[at], &expected[at - 1])
                && own < distance(&frames[at], &expected[at + 1]),
            "{name}: frame {at} is out of order"
        );
    }
}

#[test]
fn an_average_bitrate_sets_the_size_and_keeps_the_frame_order() {
    let dir = tempfile::tempdir().unwrap();
    let plan = moving_grain(dir.path());
    let plain = dir.path().join("plain.mp4");
    ok(
        "timeline-render",
        with_options(&plan, &plain, &json!({ "quality": "best" })),
    );
    let expected = luma(&plain);
    assert_eq!(expected.len(), RATE_FRAMES);
    for (index, encoder) in average_rate_encoders().into_iter().enumerate() {
        let own_rate_control = encoder == json!({ "codec": "h264" });
        let mut rates = Vec::new();
        for kbps in [1_000u32, 4_000] {
            let mut options = encoder.clone();
            options["video_bitrate"] = json!(kbps);
            let path = dir.path().join(format!("{index}-{kbps}.mp4"));
            ok("timeline-render", with_options(&plan, &path, &options));
            let bytes: u64 = video_samples(&path)
                .iter()
                .map(|sample| u64::from(sample.size))
                .sum();
            let measured = bytes as f64 * 8.0 * 30.0 / RATE_FRAMES as f64 / 1000.0;
            let ratio = measured / f64::from(kbps);
            println!("{options}: {measured} kbps");
            let lowest = if own_rate_control { 0.85 } else { 0.0 };
            assert!(
                (lowest..=1.15).contains(&ratio),
                "{options}: {measured} kbps"
            );
            assert_same_order(&luma(&path), &expected, &options);
            rates.push(measured);
        }
        assert!(rates[1] > rates[0], "{encoder}: {rates:?} kbps");
    }
}

#[test]
fn a_keyframe_interval_bounds_every_group_of_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let plan = moving_grain(dir.path());
    let plain = dir.path().join("plain.mp4");
    ok(
        "timeline-render",
        with_options(&plan, &plain, &json!({ "quality": "best" })),
    );
    let expected = luma(&plain);
    for (index, encoder) in average_rate_encoders().into_iter().enumerate() {
        for (rate, value) in [("video_bitrate", json!(2_000)), ("quality", json!("high"))] {
            for interval in [1usize, 15] {
                let mut options = encoder.clone();
                options[rate] = value.clone();
                options["keyframe_interval"] = json!(interval);
                let path = dir.path().join(format!("{index}-{rate}-{interval}.mp4"));
                ok("timeline-render", with_options(&plan, &path, &options));
                let samples = video_samples(&path);
                assert_eq!(samples.len(), RATE_FRAMES, "{options}");
                let mut keyframes: Vec<usize> =
                    (0..samples.len()).filter(|&at| samples[at].sync).collect();
                assert_eq!(keyframes[0], 0, "{options}");
                keyframes.push(samples.len());
                assert!(
                    keyframes
                        .windows(2)
                        .all(|pair| pair[1] - pair[0] <= interval),
                    "{options}: {keyframes:?}"
                );
                assert!(
                    keyframes.len() - 1 <= 2 * RATE_FRAMES / interval,
                    "{options}: {keyframes:?}"
                );
                assert_same_order(&luma(&path), &expected, &options);
            }
        }
    }
}

#[test]
fn encoder_options_are_refused_where_they_cannot_apply() {
    let plan = json!({
        "version": 1,
        "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 30 },
        "sources": []
    });
    let refused = |options: Value| error(with_options(&plan, Path::new("unused.mp4"), &options));
    assert!(
        refused(json!({ "quality": "high", "video_bitrate": 4000 }))
            .contains("either `quality` or `video_bitrate`")
    );
    for (name, value) in [
        ("video_bitrate", json!(4000)),
        ("keyframe_interval", json!(60)),
        ("require_hardware", json!(true)),
    ] {
        let with = |mut options: Value| {
            options[name] = value.clone();
            refused(options)
        };
        let message = with(json!({ "codec": "prores" }));
        assert!(
            message.contains(&format!("`{name}` needs `codec` h264 or hevc")),
            "{message}"
        );
        for mode in ["frames", "audio", "gif"] {
            let message = with(json!({ "mode": mode, "frames": ["0"] }));
            assert!(
                message.contains(&format!(
                    "`{name}` applies to mode video, not to mode {mode}"
                )),
                "{message}"
            );
        }
    }
    for (name, value) in [
        ("video_bitrate", 99),
        ("video_bitrate", 1_000_001),
        ("keyframe_interval", 0),
        ("keyframe_interval", 10_001),
    ] {
        assert!(refused(json!({ name: value })).contains(name));
    }
}

#[test]
fn a_required_hardware_encoder_is_used_or_reported_missing() {
    let dir = tempfile::tempdir().unwrap();
    let plan = moving_grain(dir.path());
    for codec in ["h264", "hevc"] {
        let path = dir.path().join(format!("{codec}.mp4"));
        let options = json!({ "codec": codec, "require_hardware": true });
        let outcome = run("timeline-render", with_options(&plan, &path, &options));
        assert!(outcome.is_err() || cfg!(target_os = "macos"));
        match outcome {
            Ok(report) => assert_eq!(report.data["video_encoder"], "hardware"),
            Err(error) => {
                let message = format!("{error:#}");
                assert!(message.contains("`require_hardware`"), "{message}");
                assert!(!path.exists());
            }
        }
    }
}
