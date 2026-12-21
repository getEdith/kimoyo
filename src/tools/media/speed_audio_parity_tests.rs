use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Map, Value, json};

use super::parity_support::{compare_images, goldens};
use crate::spec::validate;

const FROZEN: &str = "KIMOYO_SPEED_AUDIO_GOLDENS";
const RATE: f64 = 48_000.0;
const FPS: f64 = 30.0;
const SOURCE_SECONDS: f64 = 3.0;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/speed-audio")
}

#[derive(Clone, Copy, Debug)]
struct Bars {
    rms_db: f64,
    peak: f64,
    crossings: f64,
}

const STEADY: Bars = Bars {
    rms_db: 0.1,
    peak: 0.01,
    crossings: 0.005,
};

const FLUSHED: Bars = Bars {
    rms_db: 0.15,
    peak: 0.07,
    crossings: 0.015,
};

fn segments(root: &Path, name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(root.join(name).join("audio.json")).unwrap();
    let audio: Value = serde_json::from_str(&text).unwrap();
    audio["segments"].as_array().unwrap().clone()
}

fn seconds(segment: &Value, key: &str) -> f64 {
    segment[key].as_f64().unwrap()
}

fn plan(root: &Path, segments: &[Value]) -> Value {
    let frame = |seconds: f64| (seconds * FPS).round() as u64;
    let clips: Vec<Value> = segments
        .iter()
        .map(|segment| {
            json!({
                "source": "screen",
                "start": frame(seconds(segment, "output_start")),
                "end": frame(seconds(segment, "output_end")),
                "in": seconds(segment, "source_start"),
                "speed": seconds(segment, "rate"),
            })
        })
        .collect();
    json!({
        "version": 2,
        "canvas": {
            "width": 640, "height": 360, "fps": {"num": 30, "den": 1},
            "background": "#171b25"
        },
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": clips,
    })
}

fn run(args: &Value) {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap()).unwrap();
}

fn samples(path: &Path) -> Vec<f32> {
    let mut reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    assert_eq!((spec.channels, spec.sample_rate), (2, 48_000));
    let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
    reader
        .samples::<i32>()
        .map(|sample| sample.unwrap() as f32 / scale)
        .collect()
}

fn levels(samples: &[f32], start: f64, end: f64) -> [[f64; 3]; 2] {
    let frames = samples.len() / 2;
    let span = end - start;
    let lower = frames.min(((start + span * 0.1) * RATE).round() as usize);
    let upper = lower.max(frames.min(((end - span * 0.1) * RATE).round() as usize));
    let count = (upper - lower).max(1) as f64;
    [0, 1].map(|channel| {
        let (mut sum, mut peak, mut crossings, mut previous) = (0.0f64, 0.0f64, 0u32, 0.0f32);
        for frame in lower..upper {
            let value = samples[frame * 2 + channel];
            sum += f64::from(value) * f64::from(value);
            peak = peak.max(f64::from(value.abs()));
            if frame > lower && (previous < 0.0) != (value < 0.0) {
                crossings += 1;
            }
            previous = value;
        }
        [
            20.0 * (sum / count).sqrt().max(1e-9).log10(),
            peak,
            f64::from(crossings) / 2.0 / (count / RATE),
        ]
    })
}

fn flushed(segment: &Value) -> bool {
    seconds(segment, "rate") != 1.0 && seconds(segment, "source_end") >= SOURCE_SECONDS
}

fn bars(segment: &Value) -> Option<Bars> {
    match (flushed(segment), cfg!(target_os = "macos")) {
        (false, _) => Some(STEADY),
        (true, true) => Some(FLUSHED),
        (true, false) => None,
    }
}

fn check_levels(name: &str, samples: &[f32], segments: &[Value]) -> Vec<String> {
    let mut failures = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let ours = levels(
            samples,
            seconds(segment, "output_start"),
            seconds(segment, "output_end"),
        );
        let bars = bars(segment);
        for (channel, measured) in ours.iter().enumerate() {
            let golden = &segment["channels"][channel];
            let want = [
                golden["rms_dbfs"].as_f64().unwrap(),
                golden["peak"].as_f64().unwrap(),
                golden["zero_crossing_hz"].as_f64().unwrap(),
            ];
            let delta = [
                (measured[0] - want[0]).abs(),
                (measured[1] - want[1]).abs(),
                (measured[2] / want[2] - 1.0).abs(),
            ];
            println!(
                "  {name} segment {index} rate {} ch{channel}: rms {:.3} ({:+.3} dB), peak {:.3} ({:+.3}), crossings {:.3} Hz ({:+.2}%){}",
                seconds(segment, "rate"),
                measured[0],
                measured[0] - want[0],
                measured[1],
                measured[1] - want[1],
                measured[2],
                (measured[2] / want[2] - 1.0) * 100.0,
                if bars.is_none() {
                    ", not checked: Apple's spectral flush"
                } else {
                    ""
                }
            );
            if let Some(bars) = bars
                && (delta[0] > bars.rms_db || delta[1] > bars.peak || delta[2] > bars.crossings)
            {
                failures.push(format!(
                    "{name} segment {index} ch{channel}: rms {:+.3} dB, peak {:+.3}, crossings {:+.2}% beyond {bars:?}",
                    measured[0] - want[0],
                    measured[1] - want[1],
                    (measured[2] / want[2] - 1.0) * 100.0
                ));
            }
        }
    }
    failures
}

#[test]
fn timeline_render_slows_and_speeds_sound_like_studio() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &["screen.mov"]) else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let segments = segments(&goldens.root, name);
        let plan = plan(&goldens.root, &segments);
        let out = folder.path().join(name);
        let numbers: Vec<String> = frames.iter().map(|(frame, _)| frame.to_string()).collect();
        run(&json!({"plan": plan.to_string(), "mode": "frames", "frames": numbers, "output": out}));
        let pairs: Vec<(u64, RgbImage, &RgbImage)> = frames
            .iter()
            .map(|(frame, golden)| {
                let path = out.join(format!("frame-{frame:06}.png"));
                (*frame, image::open(&path).unwrap().to_rgb8(), golden)
            })
            .collect();
        let worst = compare_images(name, &pairs);
        if worst > 2 {
            failures.push(format!("{name} frames max {worst}"));
        }
        let wav = folder.path().join(format!("{name}.wav"));
        run(&json!({"plan": plan.to_string(), "mode": "audio", "output": wav}));
        let mixed = samples(&wav);
        let expected = (seconds(segments.last().unwrap(), "output_end") * RATE).round() as usize;
        assert_eq!(mixed.len() / 2, expected, "{name} sound length");
        failures.extend(check_levels(name, &mixed, &segments));
    }
    assert!(failures.is_empty(), "{failures:?}");
}
