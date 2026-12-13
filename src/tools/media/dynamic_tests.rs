use std::f64::consts::TAU;
use std::path::Path;

use super::super::decode::Source;
use super::super::encode::{Container, Depth, Spec, Writer};
use super::super::loudness::Meter;
use super::{Gains, Plan, frame_size, plan, weights};

const RATE: u32 = 48_000;

fn write(path: &Path, levels: &[(f64, f64)]) {
    let spec = Spec {
        container: Container::Wav,
        depth: Depth::F32,
        kbps: None,
    };
    let mut writer = Writer::create(path, spec, RATE, 2).unwrap();
    let mut index = 0usize;
    for &(seconds, amplitude) in levels {
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut block = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            let value = (amplitude * (TAU * 500.0 * index as f64 / f64::from(RATE)).sin()) as f32;
            block.extend_from_slice(&[value, value]);
            index += 1;
        }
        writer.write(&block).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn frames_match_loudnorm_sizes() {
    assert_eq!(frame_size(192_000, 100), 19_200);
    assert_eq!(frame_size(44_100, 100), 4_410);
    assert_eq!(frame_size(22_050, 100), 2_206);
    let total: f64 = weights().iter().sum();
    assert!((total - 1.0).abs() < 1e-12);
}

#[test]
fn steady_deltas_give_a_steady_gain() {
    let gains = Gains {
        first: 2.0,
        deltas: vec![2.0; 50],
        frame: 4800,
        prefill: frame_size(RATE, 210),
        weights: weights(),
    };
    for sample in [0, 10_079, 10_080, 100_000, 400_000, 10_000_000] {
        assert!((gains.at(sample) - 2.0).abs() < 1e-12, "{sample}");
    }
}

#[test]
fn audio_shorter_than_three_seconds_gets_one_gain() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("short.wav");
    write(&path, &[(2.0, 0.1)]);
    let (plan, measured) = plan(&mut Source::open(&path).unwrap(), -16.0, 11.0).unwrap();
    let Plan::Linear { gain } = plan else {
        panic!("short audio is normalized linearly");
    };
    assert!((20.0 * gain.log10() - (-16.0 - measured.unwrap())).abs() < 1e-9);
}

#[test]
fn a_level_jump_is_pulled_back_toward_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jump.wav");
    write(&path, &[(12.0, 0.03), (12.0, 0.3)]);
    let (plan, _) = plan(&mut Source::open(&path).unwrap(), -16.0, 11.0).unwrap();
    let Plan::Dynamic(gains) = plan else {
        panic!("long audio is normalized dynamically");
    };
    let quiet = 20.0 * gains.at(6 * RATE as usize).log10();
    let loud = 20.0 * gains.at(22 * RATE as usize).log10();
    assert!(quiet - loud > 8.0, "quiet {quiet} loud {loud}");
    let mut source = Source::open(&path).unwrap();
    let mut meter = Meter::new(2, RATE).unwrap();
    let mut stage = super::DynamicGain::new(Plan::Dynamic(gains), 2);
    let mut out = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        out.clear();
        super::super::dsp::Stage::push(&mut stage, block, &mut out).unwrap();
        meter.add(&out).unwrap();
    }
    let result = meter.finish();
    assert!(
        (result.integrated.unwrap() + 16.0).abs() < 1.5,
        "{:?}",
        result.integrated
    );
    assert!(result.range.unwrap() < 11.5, "{:?}", result.range);
}
