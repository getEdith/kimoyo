use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn json(args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.push("--json");
    let (code, out, err) = run(&all);
    assert_eq!(code, 0, "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn wav(path: &Path, rate: u32, seconds: f64, freq: f64) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for index in 0..(seconds * f64::from(rate)) as usize {
        let value = (std::f64::consts::TAU * freq * index as f64 / f64::from(rate)).sin();
        let sample = (value * 12_000.0) as i16;
        writer.write_sample(sample).unwrap();
        writer.write_sample(sample / 2).unwrap();
    }
    writer.finalize().unwrap();
}

fn frames(path: &Path) -> (u32, u16, u32) {
    let reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    (spec.sample_rate, spec.channels, reader.duration())
}

#[test]
fn generates_and_inspects_audio() {
    let dir = tempfile::tempdir().unwrap();
    let tone = dir.path().join("tone.wav");
    let made = json(&[
        "tone-generator",
        "--frequency",
        "1000",
        "--duration",
        "2",
        "--rate",
        "48000",
        "-o",
        text(&tone),
    ]);
    assert_eq!(made["frames"], 96_000);
    assert_eq!(made["files"][0]["path"], text(&tone));
    assert_eq!(frames(&tone), (48_000, 1, 96_000));
    let info = json(&["audio-inspector", text(&tone)]);
    assert_eq!(info["sample_rate"], 48_000);
    assert_eq!(info["duration"], 2.0);
    assert_eq!(info["bits_per_sample"], 16);
    let spectrum = json(&["audio-spectrogram", text(&tone), "--width", "300"]);
    assert_eq!(spectrum["note"], "B5");
    assert!(Path::new(spectrum["files"][0]["path"].as_str().unwrap()).exists());
}

#[test]
fn edits_audio_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("song.wav");
    wav(&input, 44_100, 3.0, 440.0);
    let trimmed = json(&[
        "audio-trimmer",
        text(&input),
        "--start",
        "1",
        "--end",
        "2.5",
    ]);
    let trimmed_path = dir.path().join("song-trimmed.wav");
    assert_eq!(trimmed["files"][0]["path"], text(&trimmed_path));
    assert_eq!(frames(&trimmed_path), (44_100, 2, 66_150));
    let again = json(&[
        "audio-trimmer",
        text(&input),
        "--start",
        "1",
        "--end",
        "2.5",
    ]);
    assert_eq!(
        again["files"][0]["path"],
        text(&dir.path().join("song-trimmed-2.wav"))
    );
    let mono = dir.path().join("mono.wav");
    json(&["stereo-to-mono", text(&input), "-o", text(&mono)]);
    assert_eq!(frames(&mono), (44_100, 1, 132_300));
    let fast = dir.path().join("fast.wav");
    let result = json(&[
        "audio-tempo",
        text(&input),
        "--tempo",
        "1.5",
        "-o",
        text(&fast),
    ]);
    assert_eq!(result["frames"], 88_200);
    let flac = dir.path().join("song.flac");
    let converted = json(&["wav-to-flac", text(&input), "-o", text(&flac)]);
    assert_eq!(converted["format"], "FLAC 16-bit");
    let joined = dir.path().join("joined.wav");
    json(&[
        "audio-joiner",
        text(&input),
        text(&flac),
        "--gap",
        "0.5",
        "-o",
        text(&joined),
    ]);
    assert_eq!(frames(&joined), (44_100, 2, 286_650));
    let waveform = dir.path().join("wave.svg");
    json(&["audio-waveform", text(&input), "-o", text(&waveform)]);
    assert!(
        std::fs::read_to_string(&waveform)
            .unwrap()
            .starts_with("<svg")
    );
}

#[test]
fn rejects_bad_arguments_with_exit_code_two() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    wav(&input, 8_000, 1.0, 300.0);
    let (code, _, err) = run(&["audio-speed", text(&input), "--speed", "9"]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = run(&["metronome", "--bpm", "300"]);
    assert_eq!(code, 2, "{err}");
    let (code, out, _) = run(&["audio-trimmer", text(&input), "--start", "5", "--json"]);
    assert_eq!(code, 2);
    let value: Value = serde_json::from_str(&out).unwrap();
    assert!(value["error"].as_str().unwrap().contains("past the end"));
    let bogus = dir.path().join("bogus.mp3");
    std::fs::write(&bogus, b"this is not audio").unwrap();
    let (code, _, err) = run(&["audio-inspector", text(&bogus)]);
    assert_eq!(code, 3, "{err}");
    let (code, _, err) = run(&["video-inspector", text(&bogus)]);
    assert_eq!(code, 3, "{err}");
    let (code, out, err) = run(&["video-inspector", text(&input), "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: Value = serde_json::from_str(&out).unwrap();
    assert!(value["audio_codec"].is_string(), "{out}");
    let (code, _, err) = run(&[
        "audio-converter",
        text(&input),
        "-o",
        text(&dir.path().join("x.wma")),
    ]);
    assert_eq!(code, 2, "{err}");
}

#[test]
fn new_audio_tools_work_through_unicode_paths() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Sön 音声");
    std::fs::create_dir_all(&folder).unwrap();
    let song = folder.join("ünïcödé.wav");
    wav(&song, 22_050, 2.0, 330.0);
    let aiff = folder.join("копия.aiff");
    let converted = json(&["audio-converter", text(&song), "-o", text(&aiff)]);
    assert_eq!(converted["format"], "AIFF 16-bit");
    assert_eq!(converted["frames"], 44_100);
    let info = json(&["audio-inspector", text(&aiff)]);
    assert_eq!(info["sample_rate"], 22_050);
    assert_eq!(info["channels"], 2);
    assert_eq!(info["frames"], 44_100);
    let parts = json(&[
        "audio-split",
        text(&aiff),
        "--segment",
        "0.5",
        "--format",
        "flac",
        "-o",
        text(&folder.join("parts")),
    ]);
    assert_eq!(parts["parts"], 4);
    assert_eq!(parts["files"].as_array().unwrap().len(), 4);
    assert!(folder.join("parts").join("копия-004.flac").exists());
    let looped = folder.join("loop.wav");
    json(&[
        "audio-loop",
        text(&song),
        "--times",
        "3",
        "-o",
        text(&looped),
    ]);
    assert_eq!(frames(&looped), (22_050, 2, 132_300));
    let mixed = folder.join("mix.wav");
    let mix = json(&[
        "audio-mix",
        text(&song),
        text(&looped),
        "--gains=-6,-6",
        "--length",
        "shortest",
        "-o",
        text(&mixed),
    ]);
    assert_eq!(mix["frames"], 44_100);
    let filtered = folder.join("filtered.wav");
    json(&[
        "audio-filter",
        text(&song),
        "--mode",
        "highpass",
        "--frequency",
        "120",
        "-o",
        text(&filtered),
    ]);
    assert_eq!(frames(&filtered), (22_050, 2, 44_100));
    let report = json(&["audio-silence-detect", text(&looped)]);
    assert_eq!(report["silent_ranges"], 0);
    assert_eq!(report["duration"], 6.0);
}

#[test]
fn new_audio_tools_reject_bad_input_with_exit_code_two() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    wav(&input, 8_000, 1.0, 300.0);
    let (code, _, err) = run(&[
        "audio-mix",
        text(&input),
        text(&input),
        "--gains",
        "0",
        "loud",
    ]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = run(&[
        "audio-filter",
        text(&input),
        "--mode",
        "lowpass",
        "--frequency",
        "6000",
    ]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = run(&["audio-bpm", text(&input)]);
    assert_eq!(code, 1, "{err}");
    let broken = dir.path().join("broken.wav");
    std::fs::write(&broken, b"RIFF\x10\x00\x00\x00WAVEjunk").unwrap();
    for tool in [
        "audio-split",
        "audio-loop",
        "audio-silence-detect",
        "audio-filter",
    ] {
        let mut args = vec![tool, text(&broken)];
        if tool == "audio-filter" {
            args.extend(["--mode", "lowpass"]);
        }
        let (code, _, err) = run(&args);
        assert_eq!(code, 3, "{tool}: {err}");
    }
    let (code, _, err) = run(&["video-concat", text(&input), text(&input)]);
    assert_eq!(code, 3, "{err}");
}

#[test]
fn video_codec_tools_reject_undecodable_input_with_exit_code_three() {
    let dir = tempfile::tempdir().unwrap();
    let wave = dir.path().join("a.wav");
    wav(&wave, 8_000, 0.5, 300.0);
    let fake = dir.path().join("fake.mp4");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&20u32.to_be_bytes());
    bytes.extend_from_slice(b"ftypisom\0\0\x02\0isom");
    bytes.extend_from_slice(&8u32.to_be_bytes());
    bytes.extend_from_slice(b"mdat");
    std::fs::write(&fake, bytes).unwrap();
    for tool in [
        "video-frames",
        "video-thumbnails",
        "video-to-gif",
        "video-resize",
        "video-compress",
        "video-converter",
    ] {
        for input in [&wave, &fake] {
            let mut args = vec![tool, text(input)];
            if tool == "video-resize" {
                args.extend(["--width", "64"]);
            }
            let (code, _, err) = run(&args);
            assert_eq!(code, 3, "{tool}: {err}");
        }
    }
    let (code, _, err) = run(&["video-crop", text(&fake), "--aspect", "1:1"]);
    assert_eq!(code, 3, "{err}");
    for args in [
        vec!["video-reverse", text(&fake)],
        vec!["video-fps", text(&fake), "--fps", "12"],
        vec!["video-watermark", text(&fake), "--text", "x"],
        vec!["video-loop", text(&wave)],
        vec!["video-split", text(&wave)],
    ] {
        let (code, _, err) = run(&args);
        assert_eq!(code, 3, "{}: {err}", args[0]);
    }
}

fn stepped_wav(path: &Path, levels: &[(f64, f64)]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let mut index = 0usize;
    for &(seconds, amplitude) in levels {
        for _ in 0..(seconds * 48_000.0) as usize {
            let value = (amplitude
                * (std::f64::consts::TAU * 997.0 * index as f64 / 48_000.0).sin())
                as f32;
            writer.write_sample(value).unwrap();
            writer.write_sample(value).unwrap();
            index += 1;
        }
    }
    writer.finalize().unwrap();
}

fn loudness(path: &Path) -> (f64, f64, Vec<f32>) {
    let mut reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(Result::unwrap).collect(),
        hound::SampleFormat::Int => {
            let full = f64::from(1u32 << (spec.bits_per_sample - 1));
            reader
                .samples::<i32>()
                .map(|sample| (f64::from(sample.unwrap()) / full) as f32)
                .collect()
        }
    };
    let mut meter = ebur128::EbuR128::new(
        u32::from(spec.channels),
        spec.sample_rate,
        ebur128::Mode::I | ebur128::Mode::TRUE_PEAK,
    )
    .unwrap();
    meter.add_frames_f32(&samples).unwrap();
    let peak = (0..u32::from(spec.channels))
        .map(|channel| meter.true_peak(channel).unwrap())
        .fold(0f64, f64::max);
    (
        meter.loudness_global().unwrap(),
        20.0 * peak.log10(),
        samples,
    )
}

fn rms_db(samples: &[f32]) -> f64 {
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    10.0 * (sum / samples.len() as f64).log10()
}

#[test]
fn dynamic_normalize_evens_out_the_loudness_under_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("speech.wav");
    stepped_wav(&input, &[(12.0, 0.02), (12.0, 0.5), (12.0, 0.02)]);
    let output = dir.path().join("even.wav");
    let result = json(&[
        "normalize-audio",
        text(&input),
        "--mode",
        "dynamic",
        "--target-lufs",
        "-16",
        "--ceiling-db",
        "-1.5",
        "--range-lu",
        "11",
        "--bits",
        "24",
        "-o",
        text(&output),
    ]);
    assert_eq!(result["mode"], "dynamic");
    assert_eq!(result["faded_in"], false);
    let (integrated, peak, samples) = loudness(&output);
    assert!((integrated + 16.0).abs() < 1.5, "{integrated}");
    assert!(peak <= -1.4, "{peak}");
    let quiet = rms_db(&samples[2 * 48_000 * 4..2 * 48_000 * 8]);
    let loud = rms_db(&samples[2 * 48_000 * 16..2 * 48_000 * 20]);
    assert!(
        loud - quiet < 20.0 * (0.5f64 / 0.02).log10() - 10.0,
        "{quiet} {loud}"
    );

    let encoded = dir.path().join("even.m4a");
    let result = json(&[
        "normalize-audio",
        text(&input),
        "--mode",
        "dynamic",
        "--target-lufs",
        "-16",
        "--ceiling-db",
        "-1.5",
        "--bitrate",
        "192",
        "--output",
        text(&encoded),
    ]);
    assert_eq!(result["files"][0]["path"], text(&encoded));
    assert!(encoded.metadata().unwrap().len() > 100_000);
}

#[test]
fn dynamic_normalize_refuses_silence() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("silent.wav");
    stepped_wav(&input, &[(3.0, 0.0)]);
    let output = dir.path().join("out.wav");
    let (code, _, err) = run(&[
        "normalize-audio",
        text(&input),
        "--mode",
        "dynamic",
        "-o",
        text(&output),
    ]);
    assert_ne!(code, 0);
    assert!(err.contains("silent"), "{err}");
    assert!(!output.exists());
}
