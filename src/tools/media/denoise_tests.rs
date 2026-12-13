use std::f64::consts::TAU;

use super::super::dsp::Stage;
use super::SpectralDenoise;

const RATE: u32 = 48_000;

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    fn gaussian(&mut self) -> f64 {
        (0..12).map(|_| self.next() * 0.5).sum::<f64>() / 2.0_f64.sqrt()
    }
}

fn white(seconds: f64, rms_db: f64, seed: u64) -> Vec<f32> {
    let mut noise = Noise(seed);
    let scale = 10f64.powf(rms_db / 20.0);
    let count = (seconds * f64::from(RATE)) as usize;
    (0..count)
        .map(|_| (noise.gaussian() * scale) as f32)
        .collect()
}

fn tone(seconds: f64, frequency: f64, amplitude: f64) -> Vec<f32> {
    let count = (seconds * f64::from(RATE)) as usize;
    (0..count)
        .map(|n| (amplitude * (TAU * frequency * n as f64 / f64::from(RATE)).sin()) as f32)
        .collect()
}

fn run(stage: &mut SpectralDenoise, input: &[f32], block: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for chunk in input.chunks(block) {
        stage.push(chunk, &mut out).unwrap();
    }
    stage.finish(&mut out).unwrap();
    out
}

fn rms_db(samples: &[f32]) -> f64 {
    let energy: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    10.0 * (energy / samples.len() as f64).log10()
}

fn tone_db(samples: &[f32], frequency: f64) -> f64 {
    let omega = TAU * frequency / f64::from(RATE);
    let (mut re, mut im) = (0.0, 0.0);
    for (n, &sample) in samples.iter().enumerate() {
        re += f64::from(sample) * (omega * n as f64).cos();
        im -= f64::from(sample) * (omega * n as f64).sin();
    }
    let amplitude = 2.0 * (re * re + im * im).sqrt() / samples.len() as f64;
    20.0 * amplitude.log10()
}

fn settled(samples: &[f32]) -> &[f32] {
    &samples[RATE as usize * 2..]
}

#[test]
fn output_keeps_the_input_length_for_any_block_size() {
    let input = white(1.3, -40.0, 3);
    for block in [1, 333, 4096, input.len()] {
        let out = run(
            &mut SpectralDenoise::new(1, RATE, 20.0, None),
            &input,
            block,
        );
        assert_eq!(out.len(), input.len(), "block {block}");
    }
    let stereo: Vec<f32> = input.iter().flat_map(|&s| [s, -s]).collect();
    let out = run(
        &mut SpectralDenoise::new(2, RATE, 20.0, None),
        &stereo,
        1000,
    );
    assert_eq!(out.len(), stereo.len());
}

#[test]
fn steady_white_noise_drops_by_close_to_the_requested_amount() {
    for (level, reduction) in [
        (-54.0, 20.0_f64),
        (-43.0, 20.0),
        (-31.0, 20.0),
        (-43.0, 10.0),
        (-43.0, 30.0),
    ] {
        let input = white(4.0, level, 11);
        let out = run(
            &mut SpectralDenoise::new(1, RATE, reduction as f32, None),
            &input,
            4096,
        );
        let drop = rms_db(settled(&input)) - rms_db(settled(&out));
        let least = (reduction - 1.5).min(reduction * 0.75);
        assert!(
            drop > least,
            "level {level} reduction {reduction}: dropped {drop}"
        );
        assert!(
            drop < reduction + 1.0,
            "level {level} reduction {reduction}: dropped {drop}"
        );
    }
}

#[test]
fn a_tone_survives_while_the_noise_under_it_goes() {
    let clean = tone(4.0, 440.0, 0.5);
    let hiss = white(4.0, -40.0, 23);
    let noisy: Vec<f32> = clean.iter().zip(&hiss).map(|(a, b)| a + b).collect();
    let out = run(&mut SpectralDenoise::new(1, RATE, 20.0, None), &noisy, 4096);
    let before = tone_db(settled(&noisy), 440.0);
    let after = tone_db(settled(&out), 440.0);
    assert!((before - after).abs() < 0.5, "tone {before} -> {after}");
    let residual: Vec<f32> = settled(&out)
        .iter()
        .zip(settled(&clean))
        .map(|(a, b)| a - b)
        .collect();
    let left = rms_db(&residual);
    assert!(left < -40.0 - 12.0, "residual noise {left} dBFS");
}

#[test]
fn a_fixed_noise_floor_skips_the_estimate() {
    let input = white(2.0, -40.0, 5);
    let out = run(
        &mut SpectralDenoise::new(1, RATE, 20.0, Some(-40.0)),
        &input,
        4096,
    );
    let drop = rms_db(&input[RATE as usize..]) - rms_db(&out[RATE as usize..]);
    assert!(drop > 14.0, "dropped {drop}");
}

#[test]
fn silence_stays_silent() {
    let input = vec![0.0f32; RATE as usize];
    let out = run(&mut SpectralDenoise::new(1, RATE, 20.0, None), &input, 512);
    assert!(out.iter().all(|sample| sample.abs() < 1e-6));
}

#[test]
fn the_noise_drops_from_the_first_second() {
    let input = white(3.0, -43.0, 31);
    let out = run(&mut SpectralDenoise::new(1, RATE, 20.0, None), &input, 4096);
    let start = RATE as usize / 4;
    let end = RATE as usize;
    let drop = rms_db(&input[start..end]) - rms_db(&out[start..end]);
    assert!(drop > 12.0, "first second dropped {drop}");
}

#[test]
fn a_fixed_floor_cuts_noise_below_it_fully_and_noise_above_it_lightly() {
    for (level, least, most) in [(-35.0, 11.0, 12.5), (-15.0, 0.5, 3.0)] {
        let input = white(4.0, level, 17);
        let out = run(
            &mut SpectralDenoise::new(1, RATE, 12.0, Some(-25.0)),
            &input,
            4096,
        );
        let drop = rms_db(settled(&input)) - rms_db(settled(&out));
        assert!(
            (least..most).contains(&drop),
            "noise at {level} dBFS dropped {drop}"
        );
    }
}
