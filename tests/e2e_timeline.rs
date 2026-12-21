use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const RATE: f64 = 48_000.0;
const SOURCE_SECONDS: f64 = 3.0;

fn kimoyo(args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn number(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap()
}

fn speed_plan(root: &Path, segments: &[Value]) -> String {
    let frame = |seconds: f64| (seconds * 30.0).round() as u64;
    let clips: Vec<Value> = segments
        .iter()
        .map(|segment| {
            json!({
                "source": "screen",
                "start": frame(number(segment, "output_start")),
                "end": frame(number(segment, "output_end")),
                "in": number(segment, "source_start"),
                "speed": number(segment, "rate"),
            })
        })
        .collect();
    json!({
        "version": 2,
        "canvas": {"width": 640, "height": 360, "fps": {"num": 30, "den": 1}, "background": "#171b25"},
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": clips,
    })
    .to_string()
}

fn levels(samples: &[f32], start: f64, end: f64, channel: usize) -> [f64; 3] {
    let frames = samples.len() / 2;
    let span = end - start;
    let lower = frames.min(((start + span * 0.1) * RATE).round() as usize);
    let upper = lower.max(frames.min(((end - span * 0.1) * RATE).round() as usize));
    let count = (upper - lower).max(1) as f64;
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
}

fn bars(segment: &Value) -> Option<[f64; 3]> {
    let flushed = number(segment, "rate") != 1.0 && number(segment, "source_end") >= SOURCE_SECONDS;
    match (flushed, cfg!(target_os = "macos")) {
        (false, _) => Some([0.1, 0.01, 0.005]),
        (true, true) => Some([0.15, 0.07, 0.015]),
        (true, false) => None,
    }
}

fn worst_delta(ours: &image::RgbImage, golden: &image::RgbImage) -> u8 {
    assert_eq!(ours.dimensions(), golden.dimensions());
    ours.pixels()
        .zip(golden.pixels())
        .flat_map(|(a, b)| (0..3).map(move |channel| a.0[channel].abs_diff(b.0[channel])))
        .max()
        .unwrap_or(0)
}

#[test]
fn timeline_render_cli_matches_studio_speed_goldens() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/speed-audio");
    if !root.is_dir() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for case in ["plain", "half", "double", "quarter-and-five"] {
        let audio: Value = serde_json::from_str(
            &std::fs::read_to_string(root.join(case).join("audio.json")).unwrap(),
        )
        .unwrap();
        let segments = audio["segments"].as_array().unwrap();
        let plan = speed_plan(&root, segments);
        let mut numbers: Vec<u64> = std::fs::read_dir(root.join(case))
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                name.strip_prefix("frame-")?
                    .strip_suffix(".png")?
                    .parse()
                    .ok()
            })
            .collect();
        numbers.sort_unstable();
        let frames: Vec<String> = numbers.iter().map(u64::to_string).collect();
        let stills = dir.path().join(case);
        let mut args = vec![
            "timeline-render",
            "--plan",
            &plan,
            "--mode",
            "frames",
            "--frames",
        ];
        args.extend(frames.iter().map(String::as_str));
        args.extend(["--output", text(&stills)]);
        kimoyo(&args);
        for frame in &numbers {
            let name = format!("frame-{frame:06}.png");
            let ours = image::open(stills.join(&name)).unwrap().to_rgb8();
            let golden = image::open(root.join(case).join(&name)).unwrap().to_rgb8();
            let worst = worst_delta(&ours, &golden);
            if worst > 2 {
                failures.push(format!("{case} {name} max {worst}"));
            }
        }
        let wav = dir.path().join(format!("{case}.wav"));
        let result = kimoyo(&[
            "timeline-render",
            "--plan",
            &plan,
            "--mode",
            "audio",
            "--output",
            text(&wav),
        ]);
        assert_eq!(result["samples"], audio["frames"], "{case} sound length");
        let mut reader = hound::WavReader::open(&wav).unwrap();
        let scale = (1i64 << (reader.spec().bits_per_sample - 1)) as f32;
        let samples: Vec<f32> = reader
            .samples::<i32>()
            .map(|sample| sample.unwrap() as f32 / scale)
            .collect();
        for (index, segment) in segments.iter().enumerate() {
            let Some(bars) = bars(segment) else {
                continue;
            };
            for channel in 0..2 {
                let ours = levels(
                    &samples,
                    number(segment, "output_start"),
                    number(segment, "output_end"),
                    channel,
                );
                let golden = &segment["channels"][channel];
                let deltas = [
                    (ours[0] - number(golden, "rms_dbfs")).abs(),
                    (ours[1] - number(golden, "peak")).abs(),
                    (ours[2] / number(golden, "zero_crossing_hz") - 1.0).abs(),
                ];
                if deltas.iter().zip(bars).any(|(delta, bar)| *delta > bar) {
                    failures.push(format!(
                        "{case} segment {index} ch{channel}: {ours:?} against Studio's {golden}, off by {deltas:?}, beyond {bars:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
