use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::analyze::{Binned, Binner, Spacing};
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

const RATE: u32 = 8_000;

fn run(args: Value) -> anyhow::Result<Output> {
    let tool = super::tools()
        .into_iter()
        .find(|tool| tool.name == "audio-peaks")
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn write_float_wav(path: &Path, channels: u16, frames: &[Vec<f32>]) -> String {
    let spec = hound::WavSpec {
        channels,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for frame in frames {
        for &sample in frame {
            writer.write_sample(sample).unwrap();
        }
    }
    writer.finalize().unwrap();
    path.display().to_string()
}

fn ramp(dir: &Path, frames: usize) -> String {
    let samples: Vec<Vec<f32>> = (0..frames)
        .map(|frame| vec![frame as f32 / 100_000.0])
        .collect();
    write_float_wav(&dir.join("ramp.wav"), 1, &samples)
}

fn lane(data: &Value, lane: usize) -> Vec<Vec<f64>> {
    data["peaks"][lane]
        .as_array()
        .unwrap()
        .iter()
        .map(|bin| {
            bin.as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect()
        })
        .collect()
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn per_second_bins_start_on_exact_frames() {
    let dir = tempfile::tempdir().unwrap();
    let input = ramp(dir.path(), 3 * RATE as usize);
    let output = run(json!({ "input": input, "per_second": 3.0 })).unwrap();
    let data = &output.data;
    assert_eq!(data["bins"], json!(9));
    assert_eq!(data["exact"], json!(true));
    assert_eq!(data["frames"], json!(24_000));
    assert_eq!(data["frames_per_bin"], json!(2666.666667));
    let bins = lane(data, 0);
    assert_eq!(bins.len(), 9);
    for (index, bin) in bins.iter().enumerate() {
        let start = (index as u64 * u64::from(RATE)) / 3;
        let end = ((index as u64 + 1) * u64::from(RATE)) / 3;
        assert!(
            close(bin[0], start as f64 / 100_000.0, 1e-5),
            "{index}: {bin:?}"
        );
        assert!(
            close(bin[1], (end - 1) as f64 / 100_000.0, 1e-5),
            "{index}: {bin:?}"
        );
    }
    assert_eq!(bins[4], vec![0.10666, 0.13332]);
    assert!(output.text.contains("bins: 9"));
    let even = run(json!({ "input": input, "per_second": 100.0 })).unwrap();
    assert_eq!(even.data["frames_per_bin"], json!(80));
    assert_eq!(even.data["bins"], json!(300));
}

#[test]
fn per_second_isolates_a_single_step() {
    let dir = tempfile::tempdir().unwrap();
    let samples: Vec<Vec<f32>> = (0..RATE as usize)
        .map(|frame| match frame {
            2_665 => vec![-0.75],
            2_666 => vec![0.5],
            _ => vec![0.0],
        })
        .collect();
    let input = write_float_wav(&dir.path().join("step.wav"), 1, &samples);
    let output = run(json!({ "input": input, "per_second": 3.0 })).unwrap();
    let bins = lane(&output.data, 0);
    assert_eq!(bins.len(), 3);
    assert_eq!(bins[0], vec![-0.75, 0.0]);
    assert_eq!(bins[1], vec![0.0, 0.5]);
    assert_eq!(bins[2], vec![0.0, 0.0]);
    assert_eq!(output.data["peak"], json!(0.75));
}

#[test]
fn bins_count_splits_the_whole_file_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let input = ramp(dir.path(), RATE as usize);
    let output = run(json!({ "input": input, "bins": 7 })).unwrap();
    let data = &output.data;
    assert_eq!(data["bins"], json!(7));
    assert_eq!(data["exact"], json!(true));
    assert_eq!(data["frames_per_bin"], json!(1142.857143));
    let bins = lane(data, 0);
    for (index, bin) in bins.iter().enumerate() {
        let start = index as u64 * u64::from(RATE) / 7;
        let end = (index as u64 + 1) * u64::from(RATE) / 7;
        assert!(
            close(bin[0], start as f64 / 100_000.0, 1e-5),
            "{index}: {bin:?}"
        );
        assert!(
            close(bin[1], (end - 1) as f64 / 100_000.0, 1e-5),
            "{index}: {bin:?}"
        );
    }
    let default = run(json!({ "input": input })).unwrap();
    assert_eq!(default.data["bins"], json!(2_000));
    assert_eq!(default.data["frames_per_bin"], json!(4));
}

#[test]
fn mixed_averages_and_separate_keeps_each_channel() {
    let dir = tempfile::tempdir().unwrap();
    let samples: Vec<Vec<f32>> = (0..RATE as usize).map(|_| vec![0.625, -0.125]).collect();
    let input = write_float_wav(&dir.path().join("stereo.wav"), 2, &samples);
    let mixed = run(json!({ "input": input, "bins": 4 })).unwrap();
    assert_eq!(mixed.data["channels"], json!(2));
    assert_eq!(mixed.data["lanes"], json!(1));
    assert_eq!(mixed.data["peaks"].as_array().unwrap().len(), 1);
    assert!(lane(&mixed.data, 0).iter().all(|bin| bin == &[0.25, 0.25]));
    let separate = run(json!({ "input": input, "bins": 4, "channels": "separate" })).unwrap();
    assert_eq!(separate.data["lanes"], json!(2));
    assert!(
        lane(&separate.data, 0)
            .iter()
            .all(|bin| bin == &[0.625, 0.625])
    );
    assert!(
        lane(&separate.data, 1)
            .iter()
            .all(|bin| bin == &[-0.125, -0.125])
    );
    assert_eq!(separate.data["peak"], json!(0.625));
}

fn sine(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|frame| {
            ((std::f64::consts::TAU * 220.0 * frame as f64 / f64::from(RATE)).sin() * 0.7) as f32
        })
        .collect()
}

#[test]
fn rms_matches_the_samples_of_each_bin() {
    let dir = tempfile::tempdir().unwrap();
    let mut signal = sine(2 * RATE as usize);
    for sample in &mut signal[..RATE as usize / 2] {
        *sample *= 0.25;
    }
    let frames: Vec<Vec<f32>> = signal.iter().map(|&sample| vec![sample]).collect();
    let input = write_float_wav(&dir.path().join("sine.wav"), 1, &frames);
    let output = run(json!({ "input": input, "per_second": 10.0, "rms": true })).unwrap();
    assert_eq!(output.data["rms"], json!(true));
    let bins = lane(&output.data, 0);
    assert_eq!(bins.len(), 20);
    for (index, bin) in bins.iter().enumerate() {
        let chunk = &signal[index * 800..(index + 1) * 800];
        let squares: f64 = chunk.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        let expected = (squares / chunk.len() as f64).sqrt();
        let min = chunk.iter().copied().fold(f32::INFINITY, f32::min);
        let max = chunk.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(bin.len(), 3);
        assert!(close(bin[0], f64::from(min), 1e-5), "{index}: {bin:?}");
        assert!(close(bin[1], f64::from(max), 1e-5), "{index}: {bin:?}");
        assert!(
            close(bin[2], expected, 1e-5),
            "{index}: {bin:?} vs {expected}"
        );
    }
    assert!(close(bins[0][2], 0.7 * 0.25 / 2f64.sqrt(), 1e-3));
    assert!(close(bins[10][2], 0.7 / 2f64.sqrt(), 1e-3));
}

#[test]
fn binary_formats_match_the_json() {
    let dir = tempfile::tempdir().unwrap();
    let left = sine(RATE as usize);
    let frames: Vec<Vec<f32>> = left
        .iter()
        .enumerate()
        .map(|(index, &sample)| vec![sample, if index % 2 == 0 { 0.4 } else { -0.9 }])
        .collect();
    let input = write_float_wav(&dir.path().join("pair.wav"), 2, &frames);
    let base = json!({ "input": input, "per_second": 25.0, "channels": "separate", "rms": true });
    let reference = run(base.clone()).unwrap();
    let lanes = [lane(&reference.data, 0), lane(&reference.data, 1)];
    let expected: Vec<f64> = (0..25)
        .flat_map(|bin| lanes.iter().flat_map(move |lane| lane[bin].clone()))
        .collect();
    assert_eq!(expected.len(), 25 * 2 * 3);

    let mut args = base.clone();
    args["format"] = json!("f32");
    args["output"] = json!(dir.path().join("peaks.f32").display().to_string());
    let written = run(args).unwrap();
    let bytes = fs::read(dir.path().join("peaks.f32")).unwrap();
    assert_eq!(written.data["bytes"], json!(bytes.len()));
    assert_eq!(bytes.len(), 25 * 2 * 3 * 4);
    assert!(
        written.data["layout"]
            .as_str()
            .unwrap()
            .contains("min, max, rms")
    );
    assert!(
        written.data["file"]
            .as_str()
            .unwrap()
            .ends_with("peaks.f32")
    );
    let floats: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect();
    for (index, (&got, &want)) in floats.iter().zip(&expected).enumerate() {
        assert!(
            close(f64::from(got), want, 1e-5),
            "{index}: {got} vs {want}"
        );
    }

    let mut args = base;
    args["format"] = json!("i16");
    args["output"] = json!(dir.path().join("peaks.i16").display().to_string());
    let written = run(args).unwrap();
    let bytes = fs::read(dir.path().join("peaks.i16")).unwrap();
    assert_eq!(bytes.len(), 25 * 2 * 3 * 2);
    assert_eq!(written.data["format"], json!("i16"));
    let shorts: Vec<i16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| i16::from_le_bytes(*chunk))
        .collect();
    for (index, (&got, &want)) in shorts.iter().zip(&expected).enumerate() {
        let scaled = (want * 32767.0).round();
        assert!(
            close(f64::from(got), scaled, 1.0),
            "{index}: {got} vs {scaled}"
        );
    }
    assert_eq!(shorts[4], (0.4f64 * 32767.0).round() as i16);
    assert_eq!(shorts[3], (-0.9f64 * 32767.0).round() as i16);
}

#[test]
fn json_output_file_holds_the_peaks() {
    let dir = tempfile::tempdir().unwrap();
    let input = ramp(dir.path(), RATE as usize);
    let target = dir.path().join("peaks.json");
    let written =
        run(json!({ "input": input, "bins": 10, "output": target.display().to_string() })).unwrap();
    assert!(written.data.get("peaks").is_none());
    let saved: Value = serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
    assert_eq!(saved["bins"], json!(10));
    assert_eq!(lane(&saved, 0).len(), 10);
}

fn is_invalid(args: Value) -> bool {
    run(args).is_err_and(|error| ErrorKind::of(&error) == ErrorKind::Invalid)
}

#[test]
fn too_many_inline_values_and_conflicting_options_are_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let input = ramp(dir.path(), 13 * RATE as usize);
    let error = run(json!({ "input": input, "bins": 100_001 })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
    assert!(error.to_string().contains("200000"), "{error}");
    assert!(error.to_string().contains("output"), "{error}");
    assert!(is_invalid(
        json!({ "input": input, "bins": 70_000, "rms": true })
    ));
    assert!(run(json!({ "input": input, "bins": 100_000 })).is_ok());
    let saved = dir.path().join("many.f32").display().to_string();
    assert!(
        run(json!({ "input": input, "bins": 100_001, "format": "f32", "output": saved })).is_ok()
    );
    assert!(is_invalid(
        json!({ "input": input, "bins": 10, "per_second": 10.0 })
    ));
    assert!(is_invalid(json!({ "input": input, "format": "i16" })));
    assert!(is_invalid(json!({ "input": input, "per_second": 9_000.0 })));
}

#[test]
fn compressed_sources_give_the_requested_bins() {
    let dir = tempfile::tempdir().unwrap();
    let frames: Vec<Vec<f32>> = sine(3 * RATE as usize)
        .into_iter()
        .map(|sample| vec![sample])
        .collect();
    let input = write_float_wav(&dir.path().join("tone.wav"), 1, &frames);
    let converter = super::tools()
        .into_iter()
        .find(|tool| tool.name == "audio-converter")
        .unwrap();
    for ext in ["ogg", "opus", "mp3"] {
        let target = dir.path().join(format!("tone.{ext}"));
        let args: Map<String, Value> =
            json!({ "input": input, "rate": 48_000, "output": target.display().to_string() })
                .as_object()
                .cloned()
                .unwrap();
        (converter.run)(&validate(converter.params, args).unwrap()).unwrap();
        let output =
            run(json!({ "input": target.display().to_string(), "bins": 37, "rms": true })).unwrap();
        let data = &output.data;
        assert_eq!(data["bins"], json!(37), "{ext}");
        let bins = lane(data, 0);
        assert_eq!(bins.len(), 37, "{ext}");
        assert!(
            bins.iter().all(|bin| bin[1] > 0.5 && bin[0] < -0.5),
            "{ext}: {bins:?}"
        );
        assert!(close(data["peak"].as_f64().unwrap(), 0.7, 0.1), "{ext}");
        let frames = data["frames"].as_f64().unwrap();
        let per_bin = data["frames_per_bin"].as_f64().unwrap();
        assert!(close(per_bin * 37.0, frames, 1e-3), "{ext}");
    }
}

fn binned(spacing: Spacing, frames: usize) -> Binned {
    let mut binner = Binner::new(spacing, 1, true);
    for frame in 0..frames {
        binner.push(&[frame as f32 / 100_000.0]).unwrap();
    }
    binner.finish().unwrap()
}

#[test]
fn unknown_length_merges_fine_buckets_into_approximate_bins() {
    let result = binned(Spacing::Unknown { bins: 10 }, 1_000);
    assert!(!result.exact);
    assert_eq!(result.frames, 1_000);
    let lane = &result.lanes[0];
    assert_eq!(lane.len(), 10);
    for (index, bucket) in lane.iter().enumerate() {
        let first = (index * 100) as f32 / 100_000.0;
        let last = (index * 100 + 99) as f32 / 100_000.0;
        let slack = 64.0 / 100_000.0;
        assert!(
            bucket.min <= first && bucket.min >= first - slack,
            "{index}"
        );
        assert!(bucket.max >= last && bucket.max <= last + slack, "{index}");
    }
    assert!((lane[9].max - 999.0 / 100_000.0).abs() < 1e-9);
}

#[test]
fn unknown_length_stays_exact_while_every_frame_fits() {
    let result = binned(Spacing::Unknown { bins: 10 }, 35);
    assert!(result.exact);
    let lane = &result.lanes[0];
    assert_eq!(lane.len(), 10);
    assert_eq!(lane[0].count, 3);
    assert_eq!(lane[9].count, 4);
    assert!((lane[9].min - 31.0 / 100_000.0).abs() < 1e-9);
    let short = binned(Spacing::Unknown { bins: 10 }, 4);
    assert!(short.exact);
    assert_eq!(short.lanes[0].len(), 4);
    assert!(short.lanes[0].iter().all(|bucket| bucket.count == 1));
}

#[test]
fn a_header_count_that_is_too_long_is_reported_as_approximate() {
    let result = binned(
        Spacing::Count {
            total: 100,
            bins: 10,
        },
        90,
    );
    assert!(!result.exact);
    assert_eq!(result.lanes[0].len(), 10);
    assert_eq!(result.lanes[0][9].count, 0);
    assert_eq!(result.lanes[0][0].count, 10);
    let longer = binned(
        Spacing::Count {
            total: 100,
            bins: 10,
        },
        105,
    );
    assert!(!longer.exact);
    assert_eq!(longer.lanes[0][9].count, 15);
}
