use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::decode::Source;
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = super::tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn failure(name: &str, args: Value) -> (ErrorKind, String) {
    let error = run(name, args).err().unwrap();
    (ErrorKind::of(&error), format!("{error:#}"))
}

fn sine(rate: u32, freq: f64, seconds: f64, amplitude: f32) -> Vec<f32> {
    let frames = (f64::from(rate) * seconds).round() as usize;
    (0..frames)
        .map(|index| {
            let t = index as f64 / f64::from(rate);
            (amplitude as f64 * (2.0 * std::f64::consts::PI * freq * t).sin()) as f32
        })
        .collect()
}

fn decode_all(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

fn wavpack_fixture(dir: &Path, name: &str, rate: u32, samples: &[f32]) -> PathBuf {
    let ints: Vec<i32> = samples
        .iter()
        .map(|sample| (sample * 32_767.0).round() as i32)
        .collect();
    let mut bytes = wavicle::encode_int(
        wavicle::EncodeParams {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
        },
        &ints,
    )
    .unwrap();
    bytes.extend_from_slice(b"APETAGEX\xd0\x07\x00\x00 trailing tag bytes");
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn decodes_wavpack_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let left = sine(44_100, 440.0, 1.0, 0.5);
    let right = sine(44_100, 660.0, 1.0, 0.25);
    let stereo: Vec<f32> = left
        .iter()
        .zip(&right)
        .flat_map(|(l, r)| [*l, *r])
        .collect();
    let path = wavpack_fixture(dir.path(), "tone.wv", 44_100, &stereo);
    let info = ok("audio-inspector", json!({ "input": path }));
    assert_eq!(info.data["container"], json!("WavPack"));
    assert_eq!(info.data["codec"], json!("WavPack"));
    assert_eq!(info.data["sample_rate"], json!(44_100));
    assert_eq!(info.data["channels"], json!(2));
    assert_eq!(info.data["duration"], json!(1.0));
    let (rate, channels, samples) = decode_all(&path);
    assert_eq!((rate, channels), (44_100, 2));
    let expected: Vec<i32> = stereo
        .iter()
        .map(|sample| (sample * 32_767.0).round() as i32)
        .collect();
    let decoded: Vec<i32> = samples
        .iter()
        .map(|sample| (sample * 32_768.0).round() as i32)
        .collect();
    assert_eq!(decoded, expected);
    let flac = ok(
        "audio-converter",
        json!({ "input": path, "output": dir.path().join("tone.flac") }),
    );
    assert_eq!(flac.data["frames"], json!(44_100));
}

#[test]
fn unsupported_audio_names_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let stereo: Vec<f32> = sine(8_000, 440.0, 0.5, 0.5)
        .into_iter()
        .flat_map(|sample| [sample, sample])
        .collect();
    let good = wavpack_fixture(dir.path(), "good.wv", 8_000, &stereo);
    let bytes = std::fs::read(&good).unwrap();
    let damaged = dir.path().join("damaged.wv");
    let mut broken = bytes.clone();
    for byte in broken.iter_mut().skip(80).take(200) {
        *byte ^= 0x5a;
    }
    std::fs::write(&damaged, broken).unwrap();
    let (kind, message) = failure("audio-inspector", json!({ "input": damaged }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(message.contains("WavPack"), "{message}");
    let ape = dir.path().join("song.ape");
    std::fs::write(&ape, b"MAC \x96\x0f\x00\x00 not really monkey's audio").unwrap();
    let (kind, message) = failure("audio-converter", json!({ "input": ape }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(message.contains("Monkey's Audio"), "{message}");
    let noise = dir.path().join("noise.bin");
    std::fs::write(
        &noise,
        (0..3_000u32)
            .map(|value| (value * 37 % 253) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let (kind, message) = failure("audio-inspector", json!({ "input": noise }));
    assert_eq!(kind, ErrorKind::Unsupported);
    assert!(!message.contains("core (codec)"), "{message}");
    assert!(!message.contains("unsupported feature"), "{message}");
}
