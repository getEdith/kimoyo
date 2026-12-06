use std::path::{Path, PathBuf};

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde_json::{Map, Value, json};

use super::decode::Source;
use crate::output::Output;
use crate::spec::{Invalid, validate};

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

fn is_invalid(name: &str, args: Value) -> bool {
    run(name, args).is_err_and(|error| error.downcast_ref::<Invalid>().is_some())
}

fn write_wav(path: &Path, rate: u32, channels: u16, bits: u16, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: bits,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let full = f64::from(1u32 << (bits - 1));
    for &sample in samples {
        writer
            .write_sample((f64::from(sample) * full).round().clamp(-full, full - 1.0) as i32)
            .unwrap();
    }
    writer.finalize().unwrap();
}

fn sine(rate: u32, freq: f64, seconds: f64, amplitude: f32) -> Vec<f32> {
    let frames = (seconds * f64::from(rate)).round() as usize;
    (0..frames)
        .map(|index| {
            (std::f64::consts::TAU * freq * index as f64 / f64::from(rate)).sin() as f32 * amplitude
        })
        .collect()
}

fn read(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

fn path_of(output: &Output) -> PathBuf {
    output.files[0].clone()
}

fn dominant(samples: &[f32], rate: u32) -> f64 {
    let size = samples.len().next_power_of_two() * 2;
    let mut buffer: Vec<Complex<f32>> = (0..size)
        .map(|index| {
            let value = samples.get(index).copied().unwrap_or(0.0);
            let window = if index < samples.len() {
                0.5 - 0.5
                    * (std::f64::consts::TAU * index as f64 / samples.len() as f64).cos() as f32
            } else {
                0.0
            };
            Complex::new(value * window, 0.0)
        })
        .collect();
    FftPlanner::<f32>::new()
        .plan_fft_forward(size)
        .process(&mut buffer);
    let magnitudes: Vec<f64> = buffer[..size / 2]
        .iter()
        .map(|value| f64::from(value.norm()))
        .collect();
    let bin = (2..magnitudes.len() - 1)
        .max_by(|&a, &b| magnitudes[a].total_cmp(&magnitudes[b]))
        .unwrap();
    let (a, b, c) = (
        magnitudes[bin - 1].ln(),
        magnitudes[bin].ln(),
        magnitudes[bin + 1].ln(),
    );
    let delta = 0.5 * (a - c) / (a - 2.0 * b + c);
    (bin as f64 + delta) * f64::from(rate) / size as f64
}

fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0f32, |acc, sample| acc.max(sample.abs()))
}

fn mono_fixture(dir: &Path, name: &str, rate: u32, freq: f64, seconds: f64, amp: f32) -> String {
    let path = dir.join(name);
    write_wav(&path, rate, 1, 16, &sine(rate, freq, seconds, amp));
    path.to_string_lossy().into_owned()
}

#[test]
fn trims_to_the_exact_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 440.0, 3.0, 0.5);
    let output = ok(
        "audio-trimmer",
        json!({ "input": input, "start": 0.5, "end": 2.0 }),
    );
    let (rate, channels, samples) = read(&path_of(&output));
    assert_eq!((rate, channels), (44_100, 1));
    assert_eq!(samples.len(), 66_150);
    assert_eq!(output.data["duration"], json!(1.5));
    let output = ok(
        "audio-trimmer",
        json!({ "input": input, "start": 2.5, "duration": 10.0 }),
    );
    assert_eq!(read(&path_of(&output)).2.len(), 22_050);
    assert!(is_invalid(
        "audio-trimmer",
        json!({ "input": input, "start": 2.0, "end": 1.0 })
    ));
    assert!(is_invalid(
        "audio-trimmer",
        json!({ "input": input, "start": 5.0 })
    ));
    assert!(is_invalid(
        "audio-trimmer",
        json!({ "input": input, "end": 1.0, "duration": 1.0 })
    ));
}

#[test]
fn normalizes_peak_and_loudness() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "quiet.wav", 48_000, 1_000.0, 3.0, 0.1);
    let output = ok(
        "normalize-audio",
        json!({ "input": input, "target_db": -1.0 }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert!(
        (peak(&samples) - 0.891_25).abs() < 2e-4,
        "{}",
        peak(&samples)
    );
    let output = ok(
        "normalize-audio",
        json!({ "input": input, "mode": "loudness", "target_lufs": -16.0 }),
    );
    let (_, _, samples) = read(&path_of(&output));
    let mut meter = ebur128::EbuR128::new(1, 48_000, ebur128::Mode::I).unwrap();
    meter.add_frames_f32(&samples).unwrap();
    let lufs = meter.loudness_global().unwrap();
    assert!((lufs + 16.0).abs() < 0.1, "{lufs}");
    assert_eq!(output.data["limited_by_ceiling"], json!(false));
}

#[test]
fn changes_volume_and_fades() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 441.0, 2.0, 0.8);
    let output = ok(
        "audio-volume",
        json!({ "input": input, "gain_db": -6.020_6 }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert!((peak(&samples) - 0.4).abs() < 1e-3);
    let output = ok(
        "audio-fade",
        json!({ "input": input, "fade_in": 1.0, "fade_out": 0.5 }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert_eq!(samples.len(), 88_200);
    assert!(samples[0].abs() < 1e-4);
    assert!((peak(&samples[21_800..22_300]) - 0.4).abs() < 0.01);
    assert!(peak(&samples[44_100..66_150]) > 0.79);
    assert!(samples[88_199].abs() < 1e-3);
    assert!(is_invalid("audio-fade", json!({ "input": input })));
}

#[test]
fn speed_tempo_and_pitch() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 440.0, 2.0, 0.5);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-speed",
        json!({ "input": input, "speed": 2.0 }),
    )));
    assert_eq!(samples.len(), 44_100);
    assert!((dominant(&samples, 44_100) - 880.0).abs() < 1.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-tempo",
        json!({ "input": input, "tempo": 1.6 }),
    )));
    assert_eq!(samples.len(), 55_125);
    assert!((dominant(&samples, 44_100) - 440.0).abs() < 2.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-tempo",
        json!({ "input": input, "tempo": 0.5 }),
    )));
    assert_eq!(samples.len(), 176_400);
    assert!((dominant(&samples, 44_100) - 440.0).abs() < 2.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-pitch",
        json!({ "input": input, "semitones": 12.0 }),
    )));
    assert!((samples.len() as i64 - 88_200).abs() <= 1);
    assert!((dominant(&samples, 44_100) - 880.0).abs() < 3.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-pitch",
        json!({ "input": input, "semitones": -7.0 }),
    )));
    assert!((samples.len() as i64 - 88_200).abs() <= 1);
    let expected = 440.0 * 2f64.powf(-7.0 / 12.0);
    assert!((dominant(&samples, 44_100) - expected).abs() < 2.0);
}

#[test]
fn reverses_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    let ramp: Vec<f32> = (0..3000).map(|index| index as f32 / 4000.0).collect();
    write_wav(&path, 8_000, 2, 16, &ramp);
    let output = ok("reverse-audio", json!({ "input": path }));
    let (_, channels, samples) = read(&path_of(&output));
    assert_eq!(channels, 2);
    let (_, _, original) = read(&path);
    let reversed: Vec<f32> = original
        .as_chunks::<2>()
        .0
        .iter()
        .rev()
        .flatten()
        .copied()
        .collect();
    assert_eq!(samples, reversed);
}

#[test]
fn removes_silence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gappy.wav");
    let mut samples = vec![0.0; 22_050];
    samples.extend(sine(44_100, 300.0, 1.0, 0.5));
    samples.extend(vec![0.0; 88_200]);
    samples.extend(sine(44_100, 300.0, 1.0, 0.5));
    samples.extend(vec![0.0; 44_100]);
    write_wav(&path, 44_100, 1, 16, &samples);
    let output = ok(
        "remove-silence",
        json!({ "input": path, "min_silence": 0.3, "padding": 0.1 }),
    );
    let (_, _, result) = read(&path_of(&output));
    let seconds = result.len() as f64 / 44_100.0;
    assert!((seconds - 2.4).abs() < 0.03, "{seconds}");
    assert_eq!(output.data["pauses_removed"], json!(3));
    assert!(is_invalid(
        "remove-silence",
        json!({ "input": path, "min_silence": 0.1, "padding": 0.1 })
    ));
}

#[test]
fn maps_channels() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stereo.wav");
    let left = sine(22_050, 200.0, 0.5, 0.5);
    let right = sine(22_050, 900.0, 0.5, 0.25);
    let interleaved: Vec<f32> = left
        .iter()
        .zip(&right)
        .flat_map(|(l, r)| [*l, *r])
        .collect();
    write_wav(&path, 22_050, 2, 16, &interleaved);
    let (_, channels, samples) = read(&path_of(&ok(
        "audio-channels",
        json!({ "input": path, "mode": "right" }),
    )));
    assert_eq!(channels, 1);
    assert!((dominant(&samples, 22_050) - 900.0).abs() < 2.0);
    let (_, channels, samples) = read(&path_of(&ok(
        "audio-channels",
        json!({ "input": path, "mode": "swap" }),
    )));
    assert_eq!(channels, 2);
    let (_, _, original) = read(&path);
    assert_eq!(samples[0..2], [original[1], original[0]]);
    let mono = path_of(&ok(
        "audio-channels",
        json!({ "input": path, "mode": "mono" }),
    ));
    let (_, channels, samples) = read(&mono);
    assert_eq!((channels, samples.len()), (1, left.len()));
    let (_, channels, samples) = read(&path_of(&ok(
        "audio-channels",
        json!({ "input": mono, "mode": "stereo" }),
    )));
    assert_eq!(channels, 2);
    assert!(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|frame| frame[0] == frame[1])
    );
    assert!(is_invalid(
        "audio-channels",
        json!({ "input": mono, "mode": "left" })
    ));
}

#[test]
fn converts_and_round_trips_flac() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 1_000.0, 1.0, 0.7);
    let output = ok(
        "audio-converter",
        json!({ "input": input, "rate": 48_000, "bits": "24" }),
    );
    let (rate, _, samples) = read(&path_of(&output));
    assert_eq!(rate, 48_000);
    assert_eq!(samples.len(), 48_000);
    assert!((dominant(&samples, 48_000) - 1_000.0).abs() < 1.0);
    assert_eq!(output.data["format"], json!("WAV 24-bit"));
    let flac = dir.path().join("a.flac");
    let output = ok(
        "audio-converter",
        json!({ "input": input, "output": flac.to_string_lossy() }),
    );
    assert_eq!(output.data["format"], json!("FLAC 16-bit"));
    let (_, _, original) = read(Path::new(&input));
    let (_, _, decoded) = read(&flac);
    assert_eq!(original, decoded);
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": input, "format": "flac", "bits": "32f" })
    ));
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": input, "output": dir.path().join("x.mp3").to_string_lossy() })
    ));
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": input, "output": input })
    ));
}

#[test]
fn joins_with_gaps_crossfades_and_resampling() {
    let dir = tempfile::tempdir().unwrap();
    let a = mono_fixture(dir.path(), "a.wav", 44_100, 440.0, 1.0, 0.5);
    let b = mono_fixture(dir.path(), "b.wav", 44_100, 660.0, 2.0, 0.5);
    let c = mono_fixture(dir.path(), "c.wav", 22_050, 550.0, 1.0, 0.5);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-joiner",
        json!({ "inputs": [a, b], "gap": 0.5 }),
    )));
    assert_eq!(samples.len(), 154_350);
    assert_eq!(peak(&samples[44_100..66_150]), 0.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-joiner",
        json!({ "inputs": [a, b], "crossfade": 0.25 }),
    )));
    assert_eq!(samples.len(), 121_275);
    let output = ok("audio-joiner", json!({ "inputs": [a, c, b] }));
    let (rate, _, samples) = read(&path_of(&output));
    assert_eq!(rate, 44_100);
    assert_eq!(samples.len(), 176_400);
    assert!((dominant(&samples[44_100..88_200], 44_100) - 550.0).abs() < 1.0);
    assert!(is_invalid(
        "audio-joiner",
        json!({ "inputs": [a, b], "gap": 1.0, "crossfade": 1.0 })
    ));
}

#[test]
fn draws_waveforms_and_spectrograms() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 440.0, 2.0, 0.5);
    let output = ok(
        "audio-waveform",
        json!({ "input": input, "width": 300, "height": 100 }),
    );
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(path_of(&output)).unwrap(),
    ));
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (300, 100));
    let svg = dir.path().join("wave.svg");
    ok(
        "audio-waveform",
        json!({ "input": input, "output": svg.to_string_lossy(), "channels": "separate" }),
    );
    let text = std::fs::read_to_string(&svg).unwrap();
    assert!(text.starts_with("<svg") && text.contains("<path d=\"M"));
    let output = ok(
        "audio-spectrogram",
        json!({ "input": input, "width": 200, "height": 128 }),
    );
    assert_eq!(output.data["note"], json!("A4"));
    let frequency = output.data["dominant_frequency_hz"].as_f64().unwrap();
    assert!((frequency - 440.0).abs() < 1.0, "{frequency}");
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(path_of(&output)).unwrap(),
    ));
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (200, 128));
}

#[test]
fn inspects_audio() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep.wav");
    write_wav(
        &path,
        96_000,
        2,
        24,
        &sine(96_000, 100.0, 1.5, 0.5).repeat(2),
    );
    let output = ok("audio-inspector", json!({ "input": path }));
    assert_eq!(output.data["sample_rate"], json!(96_000));
    assert_eq!(output.data["channels"], json!(2));
    assert_eq!(output.data["bits_per_sample"], json!(24));
    assert_eq!(output.data["duration"], json!(1.5));
    assert!((output.data["peak_dbfs"].as_f64().unwrap() + 6.02).abs() < 0.02);
    assert!((output.data["rms_dbfs"].as_f64().unwrap() + 9.03).abs() < 0.05);
    let bogus = dir.path().join("bogus.wav");
    std::fs::write(&bogus, b"not audio at all").unwrap();
    assert!(is_invalid("audio-inspector", json!({ "input": bogus })));
}

#[test]
fn generates_tones() {
    let dir = tempfile::tempdir().unwrap();
    let out = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    for (waveform, expected_peak) in [
        ("sine", 0.5),
        ("square", 0.5),
        ("sawtooth", 0.5),
        ("triangle", 0.5),
    ] {
        let output = ok(
            "tone-generator",
            json!({ "frequency": 1_000.0, "waveform": waveform, "duration": 1.0, "volume_db": -6.0206, "output": out(&format!("{waveform}.wav")) }),
        );
        let (_, _, samples) = read(&path_of(&output));
        assert_eq!(samples.len(), 44_100);
        assert!(
            (dominant(&samples, 44_100) - 1_000.0).abs() < 0.5,
            "{waveform}"
        );
        assert!(
            peak(&samples) < expected_peak * 1.2 && peak(&samples) > expected_peak * 0.8,
            "{waveform} {}",
            peak(&samples)
        );
    }
    assert!(is_invalid(
        "tone-generator",
        json!({ "frequency": 30_000.0, "rate": 44_100 })
    ));
    let output = ok(
        "frequency-sweep",
        json!({ "start_freq": 100.0, "end_freq": 1_000.0, "duration": 2.0, "curve": "linear", "rate": 16_000, "output": out("sweep.wav") }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert_eq!(samples.len(), 32_000);
    assert!((dominant(&samples[31_000..31_900], 16_000) - 976.0).abs() < 20.0);
    let output = ok(
        "binaural-beats",
        json!({ "base_freq": 200.0, "beat_freq": 10.0, "duration": 2.0, "output": out("beats.wav") }),
    );
    let (_, channels, samples) = read(&path_of(&output));
    assert_eq!(channels, 2);
    let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
    let right: Vec<f32> = samples.iter().skip(1).step_by(2).copied().collect();
    assert!((dominant(&left, 44_100) - 195.0).abs() < 0.5);
    assert!((dominant(&right, 44_100) - 205.0).abs() < 0.5);
}

#[test]
fn generates_noise_dtmf_and_clicks() {
    let dir = tempfile::tempdir().unwrap();
    let out = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    for color in ["white", "pink", "brown"] {
        let first = ok(
            "noise-generator",
            json!({ "color": color, "duration": 1.0, "seed": 7, "channels": "mono", "output": out(&format!("{color}1.wav")) }),
        );
        let second = ok(
            "noise-generator",
            json!({ "color": color, "duration": 1.0, "seed": 7, "channels": "mono", "output": out(&format!("{color}2.wav")) }),
        );
        let (_, _, a) = read(&path_of(&first));
        let (_, _, b) = read(&path_of(&second));
        assert_eq!(a.len(), 44_100);
        assert_eq!(a, b);
        assert!(peak(&a) > 0.05 && peak(&a) <= 0.51, "{color} {}", peak(&a));
    }
    let output = ok(
        "dtmf-generator",
        json!({ "digits": "1", "tone": 0.2, "gap": 0.1, "rate": 8_000, "output": out("one.wav") }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert_eq!(samples.len(), 2_400);
    let low = dominant(&samples[..1_600], 8_000);
    assert!(
        (low - 697.0).abs() < 5.0 || (low - 1_209.0).abs() < 5.0,
        "{low}"
    );
    assert!(is_invalid("dtmf-generator", json!({ "digits": "12x" })));
    let output = ok(
        "metronome",
        json!({ "bpm": 120.0, "bars": 1, "beats_per_bar": 4, "rate": 8_000, "output": out("click.wav") }),
    );
    let (_, _, samples) = read(&path_of(&output));
    assert_eq!(samples.len(), 16_000);
    assert_eq!(output.data["beats"], json!(4));
    for beat in 0..4 {
        let start = beat * 4_000;
        assert!(peak(&samples[start..start + 200]) > 0.1);
        assert_eq!(peak(&samples[start + 1_000..start + 3_900]), 0.0);
    }
}
