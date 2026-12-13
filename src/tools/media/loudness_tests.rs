use std::f64::consts::TAU;

use super::super::dsp::Stage;
use super::super::encode::db;
use super::{Limiter, Meter};

const RATE: u32 = 48_000;

fn sine(seconds: f64, frequency: f64, amplitude: f64) -> Vec<f32> {
    let frames = (seconds * f64::from(RATE)) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for index in 0..frames {
        let value = (amplitude * (TAU * frequency * index as f64 / f64::from(RATE)).sin()) as f32;
        out.extend_from_slice(&[value, value]);
    }
    out
}

fn measured(samples: &[f32]) -> super::Loudness {
    let mut meter = Meter::new(2, RATE).unwrap();
    for block in samples.chunks(4096 * 2) {
        meter.add(block).unwrap();
    }
    meter.finish()
}

fn limited(samples: &[f32], ceiling_db: f64) -> (Vec<f32>, f64) {
    let mut limiter = Limiter::new(2, RATE, 10f64.powf(ceiling_db / 20.0));
    let mut out = Vec::new();
    for block in samples.chunks(1000 * 2) {
        limiter.push(block, &mut out).unwrap();
    }
    limiter.finish(&mut out).unwrap();
    (out, limiter.lowest_gain())
}

#[test]
fn a_stereo_sine_reads_its_level_in_lufs_and_dbtp() {
    let result = measured(&sine(5.0, 997.0, 0.1));
    assert!(
        (result.integrated.unwrap() + 20.0).abs() < 0.1,
        "{:?}",
        result.integrated
    );
    assert!((db(result.true_peak) + 20.0).abs() < 0.1);
    assert!(result.range.unwrap() < 0.5);
}

#[test]
fn a_sine_whose_peaks_fall_between_samples_has_a_higher_true_peak() {
    let mut samples = Vec::new();
    for index in 0..RATE as usize {
        let value =
            (0.5 * (TAU * 12_000.0 * index as f64 / f64::from(RATE) + TAU / 8.0).sin()) as f32;
        samples.extend_from_slice(&[value, value]);
    }
    let result = measured(&samples);
    let sample_peak = samples
        .iter()
        .fold(0f32, |peak, sample| peak.max(sample.abs()));
    assert!(db(f64::from(sample_peak)) < -8.9, "{sample_peak}");
    assert!(
        (db(result.true_peak) - db(0.5)).abs() < 0.3,
        "{}",
        db(result.true_peak)
    );
}

#[test]
fn quiet_audio_passes_the_limiter_untouched_and_on_time() {
    let samples = sine(1.3, 440.0, 0.2);
    let (out, lowest) = limited(&samples, -1.0);
    assert_eq!(out.len(), samples.len());
    assert_eq!(lowest, 1.0);
    assert_eq!(out, samples);
}

#[test]
fn loud_bursts_are_held_under_the_true_peak_ceiling() {
    let mut samples = sine(1.0, 220.0, 0.1);
    samples.extend(sine(0.3, 3_100.0, 1.4));
    samples.extend(sine(1.0, 220.0, 0.1));
    let (out, lowest) = limited(&samples, -1.5);
    assert_eq!(out.len(), samples.len());
    assert!(lowest < 0.7, "{lowest}");
    let result = measured(&out);
    assert!(db(result.true_peak) <= -1.4, "{}", db(result.true_peak));
    let quiet_start = &out[..RATE as usize];
    assert_eq!(
        quiet_start,
        &samples[..RATE as usize],
        "nothing before the burst changes"
    );
}

#[test]
fn normalize_audio_keeps_the_loudness_target_under_a_true_peak_limiter() {
    use serde_json::{Map, Value, json};

    use super::super::encode::{Container, Depth, Spec, Writer};

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("peaky.wav");
    let mut samples = sine(6.0, 180.0, 0.04);
    for frame in samples
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .step_by(RATE as usize / 2)
        .take(12)
    {
        *frame = [0.95, -0.95];
    }
    let spec = Spec {
        container: Container::Wav,
        depth: Depth::F32,
        kbps: None,
    };
    let mut writer = Writer::create(&source, spec, RATE, 2).unwrap();
    writer.write(&samples).unwrap();
    writer.finish().unwrap();
    let tool = crate::tools::media::tools()
        .into_iter()
        .find(|tool| tool.name == "normalize-audio")
        .unwrap();
    let args: Map<String, Value> = json!({
        "input": source, "mode": "loudness", "target_lufs": -16, "ceiling_db": -1.5,
        "peak": "true", "limit": true, "output": dir.path().join("master.wav"),
    })
    .as_object()
    .cloned()
    .unwrap();
    let out = (tool.run)(&crate::spec::validate(tool.params, args).unwrap()).unwrap();
    assert_eq!(out.data["limiter"], json!(true));
    let mut decoded = super::super::decode::Source::open(&out.files[0]).unwrap();
    let mut meter = Meter::new(2, RATE).unwrap();
    let mut frames = 0;
    while let Some(block) = decoded.next_block().unwrap() {
        frames += block.len() / 2;
        meter.add(block).unwrap();
    }
    let result = meter.finish();
    assert_eq!(frames, samples.len() / 2);
    assert!(
        (result.integrated.unwrap() + 16.0).abs() <= 0.1,
        "{:?}",
        result.integrated
    );
    assert!(db(result.true_peak) <= -1.5, "{}", db(result.true_peak));
}
