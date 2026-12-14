use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn json(args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

struct Decoded {
    rate: u32,
    channels: u16,
    frames: usize,
    frequency: f64,
    peak: f32,
}

fn analyze(path: &Path) -> Decoded {
    let mut reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(Result::unwrap).collect(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / f64::from(1u32 << (spec.bits_per_sample - 1));
            reader
                .samples::<i32>()
                .map(|sample| (f64::from(sample.unwrap()) * scale) as f32)
                .collect()
        }
    };
    let first: Vec<f32> = samples.iter().step_by(channels).copied().collect();
    let middle = &first[first.len() / 5..first.len() * 4 / 5];
    let crossings = middle
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    Decoded {
        rate: spec.sample_rate,
        channels: spec.channels,
        frames: first.len(),
        frequency: crossings as f64 * f64::from(spec.sample_rate) / middle.len() as f64,
        peak: middle
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs())),
    }
}

#[test]
fn audio_converter_decodes_dolby_dts_and_lossless_files() {
    let dir = tempfile::tempdir().unwrap();
    for (name, codec, rate, channels, seconds, frequency) in [
        ("tiny-eac3.eac3", "E-AC-3", 48_000, 2, 0.5, 1000.0),
        ("tiny-dts.dts", "DTS", 48_000, 1, 0.5, 1000.0),
        ("tiny-tta.tta", "TTA", 44_100, 1, 0.5, 1000.0),
        ("tiny-ape.ape", "Monkey's Audio", 44_100, 1, 1.0, 440.0),
    ] {
        let target = dir.path().join(format!("{name}.wav"));
        json(&[
            "audio-converter",
            text(&fixture(name)),
            "--bits",
            "32f",
            "-o",
            text(&target),
        ]);
        let decoded = analyze(&target);
        assert_eq!((decoded.rate, decoded.channels), (rate, channels), "{name}");
        let duration = decoded.frames as f64 / f64::from(rate);
        assert!((duration - seconds).abs() < 0.07, "{name}: {duration}");
        assert!(
            (decoded.frequency - frequency).abs() < frequency * 0.02,
            "{name}: {}",
            decoded.frequency
        );
        assert!(
            decoded.peak > 0.02 && decoded.peak < 1.0,
            "{name}: {}",
            decoded.peak
        );
        let info = json(&["audio-inspector", text(&fixture(name))]);
        assert_eq!(info["codec"], codec, "{name}");
    }
}

#[test]
fn extract_audio_decodes_ac3_soundtracks() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-ac3.mkv", "tiny-ac3.avi"] {
        for format in ["wav", "mp3"] {
            let target = dir.path().join(format!("{name}.{format}"));
            json(&["extract-audio", text(&fixture(name)), "-o", text(&target)]);
            assert!(target.exists(), "{name} {format}");
            if format == "wav" {
                let decoded = analyze(&target);
                assert_eq!((decoded.rate, decoded.channels), (48_000, 2), "{name}");
                assert!(
                    (decoded.frequency - 1000.0).abs() < 20.0,
                    "{name}: {}",
                    decoded.frequency
                );
                assert!(decoded.peak > 0.03, "{name}: {}", decoded.peak);
            }
        }
    }
}
