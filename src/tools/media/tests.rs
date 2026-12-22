use std::path::{Path, PathBuf};

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde_json::{Map, Value, json};

use super::decode::Source;
use crate::output::Output;
use crate::spec::validate;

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
    run(name, args).is_err_and(|error| crate::spec::ErrorKind::of(&error).is_clean())
}

fn is_failed(name: &str, args: Value) -> bool {
    run(name, args)
        .is_err_and(|error| crate::spec::ErrorKind::of(&error) == crate::spec::ErrorKind::Failed)
}

const OUTCOME_TOOLS: &[&str] = &["normalize-audio", "audio-bpm", "audio-split"];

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
fn removes_only_the_silent_ends() {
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
        json!({ "input": path, "cut": "ends", "padding": 0.1 }),
    );
    let (_, _, result) = read(&path_of(&output));
    let seconds = result.len() as f64 / 44_100.0;
    assert!((seconds - 4.2).abs() < 0.03, "{seconds}");
    assert_eq!(output.data["pauses_removed"], json!(0));
    assert!((output.data["removed_seconds"].as_f64().unwrap() - 1.3).abs() < 0.03);
}

#[test]
fn short_silent_edges_are_trimmed_like_long_pauses() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("talk.wav");
    let rate = 48_000u32;
    let gap = |seconds: f64| vec![0.0; (seconds * f64::from(rate)).round() as usize];
    let mut samples = gap(0.5);
    samples.extend(sine(rate, 300.0, 1.0, 0.5));
    samples.extend(gap(0.4));
    samples.extend(sine(rate, 300.0, 1.0, 0.5));
    samples.extend(gap(2.0));
    samples.extend(sine(rate, 300.0, 1.0, 0.5));
    samples.extend(gap(0.6));
    write_wav(&path, rate, 1, 16, &samples);
    let all = ok(
        "remove-silence",
        json!({ "input": path, "min_silence": 0.8, "output": dir.path().join("all.wav") }),
    );
    let (_, _, result) = read(&path_of(&all));
    let seconds = result.len() as f64 / f64::from(rate);
    assert!((seconds - 3.8).abs() < 0.03, "{seconds}");
    assert_eq!(all.data["pauses_removed"], json!(1));
    let lead = (0.15 * f64::from(rate)) as usize;
    assert!(peak(&result[lead..lead * 2]) > 0.4);
    let ends = ok(
        "remove-silence",
        json!({ "input": path, "min_silence": 60, "padding": 0, "output": dir.path().join("ends.wav") }),
    );
    let (_, _, trimmed) = read(&path_of(&ends));
    let seconds = trimmed.len() as f64 / f64::from(rate);
    assert!((seconds - 5.4).abs() < 0.03, "{seconds}");
    assert_eq!(ends.data["pauses_removed"], json!(0));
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
        json!({ "input": input, "output": dir.path().join("x.wma").to_string_lossy() })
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
        json!({ "input": [a, b], "gap": 0.5 }),
    )));
    assert_eq!(samples.len(), 154_350);
    assert_eq!(peak(&samples[44_100..66_150]), 0.0);
    let (_, _, samples) = read(&path_of(&ok(
        "audio-joiner",
        json!({ "input": [a, b], "crossfade": 0.25 }),
    )));
    assert_eq!(samples.len(), 121_275);
    let output = ok("audio-joiner", json!({ "input": [a, c, b] }));
    let (rate, _, samples) = read(&path_of(&output));
    assert_eq!(rate, 44_100);
    assert_eq!(samples.len(), 176_400);
    assert!((dominant(&samples[44_100..88_200], 44_100) - 550.0).abs() < 1.0);
    assert!(is_invalid(
        "audio-joiner",
        json!({ "input": [a, b], "gap": 1.0, "crossfade": 1.0 })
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
fn waveforms_write_raw_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "a.wav", 44_100, 440.0, 1.0, 0.5);
    let base = json!({ "input": input, "width": 240, "height": 60, "background": "transparent" });
    let with = |extra: Value| {
        let mut args = base.clone();
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    };
    let png = ok(
        "audio-waveform",
        with(json!({ "output": dir.path().join("wave.png") })),
    );
    let reference = image::open(path_of(&png)).unwrap().to_rgba8();
    assert!(reference.pixels().any(|pixel| pixel[3] == 0));
    for (name, format) in [("wave.qoi", "qoi"), ("wave.ff", "farbfeld")] {
        let output = ok(
            "audio-waveform",
            with(json!({ "output": dir.path().join(name) })),
        );
        assert_eq!(output.data["format"], json!(format), "{name}");
        let decoded = image::load_from_memory(&std::fs::read(path_of(&output)).unwrap()).unwrap();
        assert!(decoded.color().has_alpha(), "{name} lost its alpha");
        let decoded = decoded.to_rgba8();
        assert_eq!(decoded.dimensions(), (240, 60));
        assert!(decoded == reference, "{name} pixels differ from the PNG");
    }
    let qoi = std::fs::read(dir.path().join("wave.qoi")).unwrap();
    assert!(qoi.starts_with(b"qoif") && qoi[12] == 4);
    let pnm = ok(
        "audio-waveform",
        with(json!({ "format": "pnm", "output": dir.path().join("wave.pnm") })),
    );
    assert_eq!(pnm.data["format"], json!("pnm"));
    let bytes = std::fs::read(path_of(&pnm)).unwrap();
    assert!(bytes.starts_with(b"P6"));
    let expected = crate::tools::image::encode(
        &image::DynamicImage::ImageRgba8(reference),
        crate::tools::image::Format::Pnm,
        crate::tools::image::Encoding::default(),
    )
    .unwrap();
    assert!(
        bytes == expected,
        "the PNM differs from image-convert's PNM of the PNG"
    );
    let opaque = ok(
        "audio-waveform",
        json!({ "input": input, "width": 240, "height": 60, "format": "qoi", "output": dir.path().join("solid/") }),
    );
    assert_eq!(path_of(&opaque).extension().unwrap(), "qoi");
    let solid = image::open(path_of(&opaque)).unwrap();
    assert!(!solid.color().has_alpha());
    assert!(is_invalid(
        "audio-waveform",
        with(json!({ "format": "qoi", "output": dir.path().join("wave.png") })),
    ));
    assert!(is_invalid(
        "audio-waveform",
        with(json!({ "output": dir.path().join("wave.tga") })),
    ));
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

fn write_samples(path: &Path, rate: u32, channels: u16, bits: u16, float: bool, samples: &[f32]) {
    if !float {
        write_wav(path, rate, channels, bits, samples);
        return;
    }
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for &sample in samples {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
}

fn interleave(channels: usize, mono: &[f32]) -> Vec<f32> {
    mono.iter()
        .flat_map(|&sample| {
            (0..channels).map(move |channel| sample * (1.0 - 0.25 * channel as f32))
        })
        .collect()
}

fn text_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn quantized(samples: &[f32]) -> Vec<i32> {
    samples
        .iter()
        .map(|&sample| (f64::from(sample) * 32_768.0).round() as i32)
        .collect()
}

fn ok_or_invalid(name: &str, args: Value) -> Option<Output> {
    match run(name, args.clone()) {
        Ok(output) => Some(output),
        Err(error) => {
            assert!(
                crate::spec::ErrorKind::of(&error).is_clean() || OUTCOME_TOOLS.contains(&name),
                "{name} {args}: unexpected error {error:#}"
            );
            None
        }
    }
}

fn goertzel(samples: &[f32], rate: u32, freq: f64) -> f64 {
    let (mut real, mut imag) = (0.0f64, 0.0f64);
    for (index, &sample) in samples.iter().enumerate() {
        let angle = std::f64::consts::TAU * freq * index as f64 / f64::from(rate);
        real += f64::from(sample) * angle.cos();
        imag -= f64::from(sample) * angle.sin();
    }
    2.0 * real.hypot(imag) / samples.len() as f64
}

#[test]
fn reads_every_wav_depth_and_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mono = sine(22_050, 1_000.0, 0.25, 0.5);
    let cases: [(u16, bool, u16, &str); 6] = [
        (8, false, 1, "WAV 16-bit"),
        (16, false, 2, "WAV 16-bit"),
        (16, false, 1, "WAV 16-bit"),
        (24, false, 1, "WAV 24-bit"),
        (32, false, 2, "WAV 24-bit"),
        (32, true, 2, "WAV 32-bit float"),
    ];
    for (bits, float, channels, label) in cases {
        let samples = interleave(usize::from(channels), &mono);
        let path = dir.path().join(format!("in-{bits}-{float}-{channels}.wav"));
        write_samples(&path, 22_050, channels, bits, float, &samples);
        let info = ok("audio-inspector", json!({ "input": text_of(&path) })).data;
        assert_eq!(info["frames"], json!(mono.len()), "{bits} {float}");
        assert_eq!(info["channels"], json!(channels));
        assert_eq!(info["sample_rate"], json!(22_050));
        assert_eq!(info["bits_per_sample"], json!(bits), "{bits} {float}");
        let converted = ok(
            "audio-converter",
            json!({ "input": text_of(&path), "output": text_of(&dir.path().join(format!("out-{bits}-{float}-{channels}.wav"))) }),
        );
        assert_eq!(converted.data["format"], json!(label), "{bits} {float}");
        let (rate, got_channels, decoded) = read(&path_of(&converted));
        assert_eq!((rate, got_channels), (22_050, usize::from(channels)));
        assert_eq!(decoded.len(), samples.len());
        let tolerance = if bits == 8 {
            1.0 / 127.0
        } else {
            1.0 / 32_000.0
        };
        for (a, b) in decoded.iter().zip(&samples) {
            assert!((a - b).abs() <= tolerance, "{bits} {float}: {a} vs {b}");
        }
    }
}

#[test]
fn flac_round_trip_is_bit_exact_with_a_valid_md5() {
    use md5::{Digest as _, Md5};
    let dir = tempfile::tempdir().unwrap();
    let rate = 44_100;
    let frames = 441_000;
    let mut seed = 12_345u32;
    let samples: Vec<f32> = (0..frames * 2)
        .map(|index| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let noise = f32::from((seed >> 16) as u16) / 65_536.0 - 0.5;
            let tone = (index as f32 * 0.013).sin() * 0.6;
            (tone + noise * 0.1).clamp(-0.99, 0.99)
        })
        .collect();
    let input = dir.path().join("long.wav");
    write_wav(&input, rate, 2, 16, &samples);
    let flac = dir.path().join("long.flac");
    let output = ok(
        "audio-converter",
        json!({ "input": text_of(&input), "output": text_of(&flac) }),
    );
    assert_eq!(output.data["frames"], json!(frames));
    let (_, channels, decoded) = read(&flac);
    assert_eq!(channels, 2);
    let expected = quantized(&read(&input).2);
    assert_eq!(quantized(&decoded), expected);
    let mut hasher = Md5::new();
    for value in &expected {
        hasher.update((*value as i16).to_le_bytes());
    }
    let digest = hasher.finalize();
    let bytes = std::fs::read(&flac).unwrap();
    assert_eq!(&bytes[..4], b"fLaC");
    assert_eq!(&bytes[26..42], digest.as_slice());
    let total = u64::from_be_bytes([
        0,
        0,
        0,
        bytes[21] & 0x0f,
        bytes[22],
        bytes[23],
        bytes[24],
        bytes[25],
    ]);
    assert_eq!(total, frames as u64);
    let deep = dir.path().join("deep.wav");
    let mono = sine(48_000, 997.0, 0.37, 0.7);
    write_wav(&deep, 48_000, 1, 24, &mono);
    let deep_flac = ok(
        "audio-converter",
        json!({ "input": text_of(&deep), "format": "flac" }),
    );
    assert_eq!(deep_flac.data["format"], json!("FLAC 24-bit"));
    let (_, _, a) = read(&deep);
    let (_, _, b) = read(&path_of(&deep_flac));
    assert_eq!(a, b);
}

#[test]
fn writes_aiff_that_decodes_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let stereo = interleave(2, &sine(44_100, 440.0, 0.5, 0.5));
    let input = dir.path().join("stereo.wav");
    write_wav(&input, 44_100, 2, 16, &stereo);
    let aiff = dir.path().join("stereo.aiff");
    let output = ok(
        "audio-converter",
        json!({ "input": text_of(&input), "output": text_of(&aiff) }),
    );
    assert_eq!(output.data["format"], json!("AIFF 16-bit"));
    let bytes = std::fs::read(&aiff).unwrap();
    assert_eq!(&bytes[..4], b"FORM");
    assert_eq!(&bytes[8..12], b"AIFF");
    let form = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    assert_eq!(form + 8, bytes.len());
    assert_eq!(read(&aiff), read(&input));
    let odd = dir.path().join("odd.wav");
    let mono = sine(8_000, 300.0, 1001.0 / 8_000.0, 0.4);
    assert_eq!(mono.len(), 1001);
    write_wav(&odd, 8_000, 1, 24, &mono);
    let odd_aiff = dir.path().join("odd.aif");
    let output = ok(
        "audio-converter",
        json!({ "input": text_of(&odd), "output": text_of(&odd_aiff) }),
    );
    assert_eq!(output.data["format"], json!("AIFF 24-bit"));
    let bytes = std::fs::read(&odd_aiff).unwrap();
    assert_eq!(bytes.len() % 2, 0);
    assert_eq!(read(&odd_aiff), read(&odd));
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": text_of(&input), "format": "aiff", "bits": "32f" })
    ));
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": text_of(&input), "format": "aiff", "output": text_of(&dir.path().join("x.wav")) })
    ));
    let tone = ok(
        "tone-generator",
        json!({ "duration": 0.5, "format": "aiff", "output": text_of(&dir.path().join("tone.aiff")) }),
    );
    let (rate, channels, samples) = read(&path_of(&tone));
    assert_eq!((rate, channels, samples.len()), (44_100, 1, 22_050));
}

#[test]
fn tiny_inputs_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1usize, 3] {
        let path = dir.path().join(format!("tiny-{frames}.wav"));
        let samples: Vec<f32> = (0..frames * 2).map(|index| 0.1 * index as f32).collect();
        write_wav(&path, 44_100, 2, 16, &samples);
        let input = text_of(&path);
        let calls = [
            ("audio-inspector", json!({ "input": input })),
            ("audio-waveform", json!({ "input": input })),
            ("audio-spectrogram", json!({ "input": input })),
            ("audio-trimmer", json!({ "input": input, "start": 0.0 })),
            (
                "audio-fade",
                json!({ "input": input, "fade_in": 1.0, "fade_out": 1.0 }),
            ),
            ("audio-volume", json!({ "input": input, "gain_db": -3.0 })),
            ("normalize-audio", json!({ "input": input })),
            (
                "normalize-audio",
                json!({ "input": input, "mode": "loudness" }),
            ),
            ("audio-speed", json!({ "input": input, "speed": 2.0 })),
            ("audio-speed", json!({ "input": input, "speed": 0.25 })),
            ("audio-tempo", json!({ "input": input, "tempo": 0.5 })),
            ("audio-tempo", json!({ "input": input, "tempo": 4.0 })),
            ("audio-pitch", json!({ "input": input, "semitones": 3.0 })),
            ("reverse-audio", json!({ "input": input })),
            ("remove-silence", json!({ "input": input })),
            ("audio-channels", json!({ "input": input, "mode": "mono" })),
            ("audio-converter", json!({ "input": input, "rate": 48_000 })),
            (
                "audio-converter",
                json!({ "input": input, "format": "flac" }),
            ),
            (
                "audio-converter",
                json!({ "input": input, "format": "aiff" }),
            ),
            (
                "audio-joiner",
                json!({ "input": [input, input], "crossfade": 1.0 }),
            ),
            ("audio-split", json!({ "input": input, "segment": 0.1 })),
            ("audio-split", json!({ "input": input, "mode": "silence" })),
            ("audio-loop", json!({ "input": input, "times": 3 })),
            ("audio-mix", json!({ "input": [input, input] })),
            ("audio-silence-detect", json!({ "input": input })),
            ("audio-bpm", json!({ "input": input })),
            ("audio-filter", json!({ "input": input, "mode": "lowpass" })),
        ];
        for (name, args) in calls {
            let _ = ok_or_invalid(name, args);
        }
        let flac = ok(
            "audio-converter",
            json!({ "input": input, "format": "flac" }),
        );
        assert_eq!(read(&path_of(&flac)).2.len(), frames * 2);
        let reversed = ok("reverse-audio", json!({ "input": input }));
        let mut expected = quantized(&samples);
        let flipped: Vec<i32> = expected.chunks(2).rev().flat_map(<[i32]>::to_vec).collect();
        assert_eq!(quantized(&read(&path_of(&reversed)).2), flipped);
        let looped = ok("audio-loop", json!({ "input": input, "times": 3 }));
        expected = expected.repeat(3);
        assert_eq!(quantized(&read(&path_of(&looped)).2), expected);
    }
}

#[test]
fn silence_only_audio_is_handled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("silence.wav");
    write_wav(&path, 16_000, 2, 16, &vec![0.0; 32_000]);
    let input = text_of(&path);
    assert!(is_failed("normalize-audio", json!({ "input": input })));
    assert!(is_failed(
        "normalize-audio",
        json!({ "input": input, "mode": "loudness" })
    ));
    assert!(is_invalid("remove-silence", json!({ "input": input })));
    assert!(is_failed(
        "audio-split",
        json!({ "input": input, "mode": "silence" })
    ));
    assert!(is_failed("audio-bpm", json!({ "input": input })));
    let report = ok("audio-silence-detect", json!({ "input": input })).data;
    assert_eq!(report["silent_ranges"], json!(1));
    assert_eq!(
        report["ranges"][0],
        json!({ "start": 0.0, "end": 1.0, "duration": 1.0 })
    );
    let info = ok("audio-inspector", json!({ "input": input })).data;
    assert_eq!(info["frames"], json!(16_000));
    assert_eq!(info["peak_dbfs"], Value::Null);
    let spectrum = ok("audio-spectrogram", json!({ "input": input })).data;
    assert!(spectrum.get("dominant_frequency_hz").is_none());
    let flac = ok(
        "audio-converter",
        json!({ "input": input, "format": "flac" }),
    );
    assert_eq!(read(&path_of(&flac)).2, vec![0.0; 32_000]);
}

#[test]
fn damaged_audio_gives_clean_errors() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.wav");
    std::fs::write(&empty, b"").unwrap();
    let garbage = dir.path().join("garbage.wav");
    std::fs::write(
        &garbage,
        (0..4_000u32)
            .map(|value| (value * 31 % 251) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    for path in [&empty, &garbage] {
        assert!(is_invalid(
            "audio-inspector",
            json!({ "input": text_of(path) })
        ));
        assert!(is_invalid(
            "audio-converter",
            json!({ "input": text_of(path) })
        ));
    }
    let whole = dir.path().join("whole.wav");
    let samples = sine(8_000, 440.0, 1.0, 0.5);
    write_wav(&whole, 8_000, 1, 16, &samples);
    let bytes = std::fs::read(&whole).unwrap();
    let truncated = dir.path().join("truncated.wav");
    std::fs::write(&truncated, &bytes[..bytes.len() * 6 / 10]).unwrap();
    if let Some(output) = ok_or_invalid(
        "audio-converter",
        json!({ "input": text_of(&truncated), "format": "flac" }),
    ) {
        let frames = output.data["frames"].as_u64().unwrap();
        assert!(frames > 0 && frames < 8_000, "{frames}");
        assert_eq!(
            quantized(&read(&path_of(&output)).2),
            quantized(&samples[..frames as usize])
        );
    }
    let header_only = dir.path().join("header.wav");
    std::fs::write(&header_only, &bytes[..44]).unwrap();
    let _ = ok_or_invalid("audio-inspector", json!({ "input": text_of(&header_only) }));
    assert!(is_invalid(
        "audio-converter",
        json!({ "input": text_of(&header_only) })
    ));
    let flac = path_of(&ok(
        "audio-converter",
        json!({ "input": text_of(&whole), "format": "flac" }),
    ));
    let flac_bytes = std::fs::read(&flac).unwrap();
    let half_flac = dir.path().join("half.flac");
    std::fs::write(&half_flac, &flac_bytes[..flac_bytes.len() / 2]).unwrap();
    let _ = ok_or_invalid("audio-inspector", json!({ "input": text_of(&half_flac) }));
    let _ = ok_or_invalid("audio-converter", json!({ "input": text_of(&half_flac) }));
}

#[test]
fn unicode_paths_work_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Mïx ünïcödé 音声");
    std::fs::create_dir_all(&folder).unwrap();
    let tone = folder.join("тон 🎵.wav");
    ok(
        "tone-generator",
        json!({ "duration": 1.0, "output": text_of(&tone) }),
    );
    let flac = ok(
        "audio-converter",
        json!({ "input": text_of(&tone), "format": "flac" }),
    );
    assert_eq!(path_of(&flac), folder.join("тон 🎵.flac"));
    let aiff = ok(
        "audio-converter",
        json!({ "input": text_of(&tone), "format": "aiff" }),
    );
    assert_eq!(read(&path_of(&aiff)).2.len(), 44_100);
    let parts = ok(
        "audio-split",
        json!({ "input": text_of(&tone), "segment": 0.5 }),
    );
    assert_eq!(parts.files.len(), 2);
    assert_eq!(
        parts.files[0],
        folder.join("тон 🎵-parts").join("тон 🎵-001.wav")
    );
    let report = ok(
        "audio-silence-detect",
        json!({ "input": text_of(&path_of(&flac)) }),
    );
    assert_eq!(report.data["silent_ranges"], json!(0));
}

#[test]
fn filters_shape_the_spectrum() {
    let dir = tempfile::tempdir().unwrap();
    let rate = 44_100;
    let low = sine(rate, 200.0, 1.0, 0.4);
    let high = sine(rate, 5_000.0, 1.0, 0.4);
    let mixed: Vec<f32> = low.iter().zip(&high).map(|(a, b)| a + b).collect();
    let input = dir.path().join("mixed.wav");
    write_samples(&input, rate, 1, 32, true, &mixed);
    let steady = |output: &Output| read(&path_of(output)).2[8_820..44_100].to_vec();
    let db = |value: f64| 20.0 * (value / 0.4).log10();
    let lowpass = ok(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "lowpass", "frequency": 1_000.0, "stages": 2 }),
    );
    let samples = steady(&lowpass);
    assert!(db(goertzel(&samples, rate, 200.0)).abs() < 0.5);
    assert!(db(goertzel(&samples, rate, 5_000.0)) < -40.0);
    let highpass = ok(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "highpass", "frequency": 1_000.0, "stages": 2 }),
    );
    let samples = steady(&highpass);
    assert!(db(goertzel(&samples, rate, 5_000.0)).abs() < 0.5);
    assert!(db(goertzel(&samples, rate, 200.0)) < -40.0);
    let hum = dir.path().join("hum.wav");
    write_samples(&hum, rate, 1, 32, true, &sine(rate, 1_000.0, 1.0, 0.4));
    let notched = ok(
        "audio-filter",
        json!({ "input": text_of(&hum), "mode": "notch", "frequency": 1_000.0, "q": 2.0 }),
    );
    assert!(goertzel(&steady(&notched), rate, 1_000.0) < 0.004);
    let boosted = ok(
        "audio-filter",
        json!({ "input": text_of(&hum), "mode": "peak", "frequency": 1_000.0, "gain_db": 6.0 }),
    );
    assert!((db(goertzel(&steady(&boosted), rate, 1_000.0)) - 6.0).abs() < 0.1);
    let shelf = ok(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "lowshelf", "frequency": 1_000.0, "gain_db": -12.0 }),
    );
    let samples = steady(&shelf);
    assert!((db(goertzel(&samples, rate, 200.0)) + 12.0).abs() < 1.0);
    assert!(db(goertzel(&samples, rate, 5_000.0)).abs() < 0.5);
    let shelf = ok(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "highshelf", "frequency": 1_000.0, "gain_db": 6.0 }),
    );
    let samples = steady(&shelf);
    assert!(db(goertzel(&samples, rate, 200.0)).abs() < 0.5);
    assert!((db(goertzel(&samples, rate, 5_000.0)) - 6.0).abs() < 0.5);
    assert_eq!(read(&path_of(&shelf)).2.len(), mixed.len());
    assert!(is_invalid(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "lowpass", "frequency": 30_000.0 })
    ));
    assert!(is_invalid(
        "audio-filter",
        json!({ "input": text_of(&input), "mode": "peak" })
    ));
}

#[test]
fn detects_silence_at_window_precision() {
    let dir = tempfile::tempdir().unwrap();
    let rate = 8_000;
    let mut samples = Vec::new();
    for (seconds, sound) in [
        (1.0, true),
        (0.75, false),
        (0.5, true),
        (0.2, false),
        (0.3, true),
        (1.0, false),
    ] {
        let block = sine(rate, 400.0, seconds, 0.5);
        samples.extend(block.iter().map(|&value| if sound { value } else { 0.0 }));
    }
    let input = dir.path().join("speech.wav");
    write_wav(&input, rate, 1, 16, &samples);
    let report = ok("audio-silence-detect", json!({ "input": text_of(&input) })).data;
    assert_eq!(
        report["ranges"],
        json!([
            { "start": 1.0, "end": 1.75, "duration": 0.75 },
            { "start": 2.75, "end": 3.75, "duration": 1.0 },
        ])
    );
    assert_eq!(report["silent_seconds"], json!(1.75));
    assert_eq!(report["duration"], json!(3.75));
    let fine = ok(
        "audio-silence-detect",
        json!({ "input": text_of(&input), "min_silence": 0.1 }),
    )
    .data;
    assert_eq!(fine["silent_ranges"], json!(3));
    assert_eq!(
        fine["ranges"][1],
        json!({ "start": 2.25, "end": 2.45, "duration": 0.2 })
    );
    let parts = ok(
        "audio-split",
        json!({ "input": text_of(&input), "mode": "silence", "output": text_of(&dir.path().join("parts")) }),
    );
    assert_eq!(parts.files.len(), 2);
    assert_eq!(read(&parts.files[0]).2.len(), 8_000);
    assert_eq!(read(&parts.files[1]).2.len(), 4_000 + 1_600 + 2_400);
    assert_eq!(parts.data["sections"][1]["start"], json!(1.75));
}

#[test]
fn estimates_tempo_of_click_tracks() {
    let dir = tempfile::tempdir().unwrap();
    for bpm in [75.0, 97.0, 120.0, 168.0] {
        let click = dir.path().join(format!("click-{bpm}.wav"));
        ok(
            "metronome",
            json!({ "bpm": bpm, "duration": 16.0, "output": text_of(&click) }),
        );
        let found = ok("audio-bpm", json!({ "input": text_of(&click) })).data;
        let estimate = found["bpm"].as_f64().unwrap();
        assert!((estimate - bpm).abs() < 1.0, "{bpm}: {estimate}");
        assert!(found["confidence"].as_f64().unwrap() > 0.3);
    }
    let short = mono_fixture(dir.path(), "short.wav", 44_100, 440.0, 0.3, 0.5);
    assert!(is_failed("audio-bpm", json!({ "input": short })));
    assert!(is_invalid(
        "audio-bpm",
        json!({ "input": short, "min_bpm": 150.0, "max_bpm": 100.0 })
    ));
}

#[test]
fn splits_by_time_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "talk.wav", 44_100, 330.0, 2.5, 0.5);
    let parts = ok("audio-split", json!({ "input": input, "segment": 1.0 }));
    assert_eq!(parts.files.len(), 3);
    assert!(parts.files[0].starts_with(dir.path().join("talk-parts")));
    let lengths: Vec<usize> = parts.files.iter().map(|path| read(path).2.len()).collect();
    assert_eq!(lengths, vec![44_100, 44_100, 22_050]);
    let joined: Vec<f32> = parts.files.iter().flat_map(|path| read(path).2).collect();
    assert_eq!(quantized(&joined), quantized(&read(Path::new(&input)).2));
    let again = ok(
        "audio-split",
        json!({ "input": input, "segment": 2.0, "format": "flac" }),
    );
    assert!(again.files[0].starts_with(dir.path().join("talk-parts-2")));
    assert_eq!(again.files[1].extension().unwrap(), "flac");
    assert!(is_invalid(
        "audio-split",
        json!({ "input": input, "output": input })
    ));
}

#[test]
fn loops_with_gaps_and_lengths() {
    let dir = tempfile::tempdir().unwrap();
    let input = mono_fixture(dir.path(), "beat.wav", 8_000, 500.0, 0.5, 0.5);
    let original = quantized(&read(Path::new(&input)).2);
    let looped = ok(
        "audio-loop",
        json!({ "input": input, "times": 3, "gap": 0.25 }),
    );
    let samples = quantized(&read(&path_of(&looped)).2);
    assert_eq!(samples.len(), 16_000);
    assert_eq!(&samples[6_000..10_000], original.as_slice());
    assert!(samples[4_000..6_000].iter().all(|&value| value == 0));
    assert_eq!(looped.data["repeats"], json!(3));
    let filled = ok("audio-loop", json!({ "input": input, "duration": 1.3 }));
    let samples = quantized(&read(&path_of(&filled)).2);
    assert_eq!(samples.len(), 10_400);
    assert_eq!(&samples[8_000..], &original[..2_400]);
    let default = ok("audio-loop", json!({ "input": input }));
    assert_eq!(default.data["frames"], json!(8_000));
    assert!(is_invalid(
        "audio-loop",
        json!({ "input": input, "times": 2, "duration": 3.0 })
    ));
}

#[test]
fn mixes_with_gains_offsets_and_lengths() {
    let dir = tempfile::tempdir().unwrap();
    let a_path = mono_fixture(dir.path(), "a.wav", 8_000, 300.0, 1.0, 0.25);
    let b_path = mono_fixture(dir.path(), "b.wav", 8_000, 500.0, 0.5, 0.25);
    let a = read(Path::new(&a_path)).2;
    let b = read(Path::new(&b_path)).2;
    let mixed = read(&path_of(&ok(
        "audio-mix",
        json!({ "input": [a_path, b_path] }),
    )))
    .2;
    assert_eq!(mixed.len(), 8_000);
    for index in 0..8_000 {
        let expected = a[index] + b.get(index).copied().unwrap_or(0.0);
        assert!((mixed[index] - expected).abs() < 1e-4, "{index}");
    }
    let late = read(&path_of(&ok(
        "audio-mix",
        json!({ "input": [a_path, b_path], "offsets": ["0", "0.75"] }),
    )))
    .2;
    assert_eq!(late.len(), 10_000);
    assert!((late[6_100] - (a[6_100] + b[100])).abs() < 1e-4);
    assert!((late[9_000] - b[3_000]).abs() < 1e-4);
    let shortest = ok(
        "audio-mix",
        json!({ "input": [a_path, b_path], "length": "shortest" }),
    );
    assert_eq!(shortest.data["frames"], json!(4_000));
    let first = ok(
        "audio-mix",
        json!({ "input": [a_path, b_path], "offsets": ["0", "0.75"], "length": "first" }),
    );
    assert_eq!(first.data["frames"], json!(8_000));
    let half = read(&path_of(&ok(
        "audio-mix",
        json!({ "input": [a_path, b_path], "gains": ["-6.0206", "-60"] }),
    )))
    .2;
    assert!((half[100] - (a[100] * 0.5 + b[100] * 0.001)).abs() < 1e-4);
    let stereo = dir.path().join("stereo.wav");
    write_wav(
        &stereo,
        16_000,
        2,
        16,
        &interleave(2, &sine(16_000, 200.0, 0.25, 0.3)),
    );
    let wide = ok("audio-mix", json!({ "input": [a_path, text_of(&stereo)] }));
    assert_eq!(wide.data["channels"], json!(2));
    assert_eq!(wide.data["sample_rate"], json!(16_000));
    assert_eq!(wide.data["frames"], json!(16_000));
    assert!(is_invalid(
        "audio-mix",
        json!({ "input": [a_path, b_path], "gains": ["0"] })
    ));
    assert!(is_invalid(
        "audio-mix",
        json!({ "input": [a_path, b_path], "gains": ["0", "loud"] })
    ));
    assert!(is_invalid(
        "audio-mix",
        json!({ "input": [a_path, b_path], "offsets": ["0", "-1"] })
    ));
    assert!(is_invalid(
        "audio-mix",
        json!({ "input": [a_path, b_path], "output": a_path })
    ));
}
