use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::decode::Source;
use super::encode::{Container, Depth, Spec, Writer};
use super::lossy::Codec;
use super::mp4;
use crate::spec::validate;

const FPS: f64 = 30.0;
const ONSET: f64 = 0.5;
const WINDOW: (f64, f64) = (0.6, 1.4);
const LEVEL_DB: f64 = 0.1;
const LONGER: f64 = 0.0004;

struct Sound {
    rate: u32,
    channels: usize,
    samples: Vec<f32>,
}

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plan-v2/sound-settings")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn wave(path: &Path, rate: u32, seconds: f64, tones: &[(f64, f64)], mask: u32) {
    let (first, last) = (i64::from(rate / 2), i64::from(rate) * 5 / 2);
    let count = (seconds * f64::from(rate)).round() as i64;
    let size = count as u32 * tones.len() as u32 * 3;
    let mut data = b"RIFF".to_vec();
    data.extend((60 + size + size % 2).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(40u32.to_le_bytes());
    data.extend(0xFFFEu16.to_le_bytes());
    data.extend((tones.len() as u16).to_le_bytes());
    data.extend(rate.to_le_bytes());
    data.extend((rate * tones.len() as u32 * 3).to_le_bytes());
    data.extend((tones.len() as u16 * 3).to_le_bytes());
    data.extend(24u16.to_le_bytes());
    data.extend(22u16.to_le_bytes());
    data.extend(24u16.to_le_bytes());
    data.extend(mask.to_le_bytes());
    data.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]);
    data.extend(b"data");
    data.extend(size.to_le_bytes());
    for index in 0..count {
        for (frequency, level) in tones {
            let time = (index - first) as f64 / f64::from(rate);
            let value = if (first..last).contains(&index) {
                level * (2.0 * PI * frequency * time).cos()
            } else {
                0.0
            };
            data.extend(&((value * 8_388_607.0).round() as i32).to_le_bytes()[..3]);
        }
    }
    if size % 2 == 1 {
        data.push(0);
    }
    std::fs::write(path, data).unwrap();
}

fn render(source: &Path, gain_db: f64, speed: f64, options: &Value, output: &Path) {
    let plan = json!({
        "version": 2,
        "canvas": {"width": 64, "height": 36, "fps": {"num": 30, "den": 1}, "frames": 90},
        "sources": [{"id": "sound", "path": source, "kind": "audio"}],
        "audio": [{"source": "sound", "start": 0, "gain_db": gain_db, "speed": speed}],
    });
    let mut args = options.as_object().cloned().unwrap();
    args.insert("plan".to_owned(), Value::String(plan.to_string()));
    args.insert("output".to_owned(), json!(output));
    run(args).unwrap();
}

fn run(args: Map<String, Value>) -> anyhow::Result<crate::output::Output> {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    (tool.run)(&validate(tool.params, args)?)
}

fn read(path: &Path) -> Sound {
    let mut source = Source::open(path).unwrap();
    let (rate, channels) = (source.rate, source.channels);
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    Sound {
        rate,
        channels,
        samples,
    }
}

impl Sound {
    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    fn channel(&self, channel: usize) -> Vec<f64> {
        self.samples
            .iter()
            .skip(channel)
            .step_by(self.channels)
            .map(|sample| f64::from(*sample))
            .collect()
    }

    fn tone(&self, channel: usize, frequency: f64, offset: f64) -> (f64, f64) {
        let rate = f64::from(self.rate);
        let begin = ((WINDOW.0 - offset) * rate).round() as usize;
        let count = ((WINDOW.1 - WINDOW.0) * rate).round() as usize;
        let step = 2.0 * PI * frequency / rate;
        let origin = (begin as f64 / rate + offset - ONSET) * 2.0 * PI * frequency;
        let (mut re, mut im) = (0.0, 0.0);
        for (index, sample) in self.channel(channel)[begin..begin + count]
            .iter()
            .enumerate()
        {
            let angle = origin + step * index as f64;
            re += sample * angle.cos();
            im += sample * angle.sin();
        }
        let scale = 2.0 / count as f64;
        let (re, im) = (re * scale, im * scale);
        (re.hypot(im), im.atan2(re) / step)
    }

    fn peak(&self, from: f64, to: f64) -> f64 {
        let at = |seconds: f64| {
            ((seconds * f64::from(self.rate)).max(0.0) as usize).min(self.frames()) * self.channels
        };
        self.samples[at(from)..at(to)]
            .iter()
            .map(|sample| f64::from(sample.abs()))
            .fold(0.0, f64::max)
    }
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-9).log10()
}

fn sources(root: &Path, manifest: &Value) -> Vec<(String, PathBuf, f64, u32)> {
    manifest["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|source| {
            let name = source["name"].as_str().unwrap().to_owned();
            let rate = source["sample_rate"].as_u64().unwrap() as u32;
            let tones: Vec<(f64, f64)> = source["tones"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tone| {
                    (
                        tone["frequency"].as_f64().unwrap(),
                        tone["level"].as_f64().unwrap(),
                    )
                })
                .collect();
            let path = root.join(format!("{name}.wav"));
            let mask = match tones.len() {
                1 => 0x4,
                2 => 0x3,
                _ => 0x3F,
            };
            wave(
                &path,
                rate,
                source["seconds"].as_f64().unwrap(),
                &tones,
                mask,
            );
            (name, path, source["track_gain_db"].as_f64().unwrap(), rate)
        })
        .collect()
}

#[test]
fn sound_settings_match_studio() {
    let root = tempfile::tempdir().unwrap();
    let manifest = fixture("manifest.json");
    let levels = fixture("levels.json");
    let sources = sources(root.path(), &manifest);
    let mut failures = Vec::new();
    for (golden, measured) in manifest["goldens"]
        .as_array()
        .unwrap()
        .iter()
        .zip(levels["goldens"].as_array().unwrap())
    {
        let name = golden["name"].as_str().unwrap();
        assert_eq!(measured["name"], name);
        let settings = &golden["settings"];
        let source = golden["source"].as_str().unwrap().trim_end_matches(".wav");
        let (_, path, gain, source_rate) = sources.iter().find(|entry| entry.0 == source).unwrap();
        let movie = settings["export"] == "export";
        let channels = settings["channels"].as_u64().unwrap() as usize;
        let rate = settings["sample_rate"].as_u64().unwrap() as u32;
        let first = settings["start_frame"].as_u64().unwrap();
        let last = settings["end_frame"].as_u64().unwrap();
        let compressed = settings["bit_rate"] != 0;
        let mut options = json!({
            "mode": if movie { "video" } else { "audio" },
            "sample_rate": rate.to_string(),
            "channels": if channels == 1 { "mono" } else { "stereo" },
            "start_frame": first,
            "end_frame": last,
        });
        if movie {
            options["audio_codec"] = json!(if compressed { "aac" } else { "pcm" });
        }
        if compressed {
            options["bitrate"] = json!(settings["bit_rate"].as_u64().unwrap() / 1000);
        }
        let output = root.path().join(name);
        render(path, *gain, 1.0, &options, &output);
        let sound = read(&output);
        if (sound.rate, sound.channels) != (rate, channels) {
            failures.push(format!("{name}: {} Hz, {}", sound.rate, sound.channels));
            continue;
        }
        let offset = first as f64 / FPS;
        let seconds = (last - first) as f64 / FPS;
        let theirs = measured["frames"].as_f64().unwrap() / f64::from(rate);
        let ours = sound.frames() as f64 / f64::from(rate);
        if (ours - seconds).abs() * f64::from(rate) > 0.5
            || (source != "short" && !(0.0..=LONGER).contains(&(ours - theirs)))
        {
            failures.push(format!("{name}: lasts {ours}, Studio's {theirs}"));
        }
        let slack = f64::from(rate) / f64::from(rate.min(*source_rate)) + 0.01;
        for (channel, expected) in measured["channels"].as_array().unwrap().iter().enumerate() {
            for tone in expected["tones"].as_array().unwrap() {
                let hz = tone["hz"].as_f64().unwrap();
                let (amp, delay) = sound.tone(channel, hz, offset);
                let level = db(amp / tone["amp"].as_f64().unwrap());
                let shift = delay - tone["delay_samples"].as_f64().unwrap();
                if level.abs() > LEVEL_DB || shift.abs() > slack || delay.abs() > 0.01 {
                    failures.push(format!(
                        "{name}: channel {channel} {hz} Hz is {level:.3} dB off, {shift:.3} samples from Studio's, {delay:.3} from exact"
                    ));
                }
            }
        }
        let quiet = if compressed { 1e-3 } else { 1e-6 };
        let edge = 0.05;
        let silence = sound
            .peak(0.0, ONSET - offset - edge)
            .max(sound.peak(2.5 - offset + edge, seconds))
            .max(if source == "short" {
                sound.peak(1.51 - offset + edge, seconds)
            } else {
                0.0
            });
        if silence > quiet {
            failures.push(format!("{name}: silence reaches {silence}"));
        }
        let loudest = measured["channels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|channel| channel["peak"].as_f64().unwrap())
            .fold(0.0, f64::max);
        if loudest >= 1.0 && !compressed && sound.peak(0.0, seconds) < 0.999 {
            failures.push(format!("{name}: does not reach full level"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const SIX: [(f64, f64); 6] = [
    (300.0, 0.1),
    (500.0, 0.1),
    (700.0, 0.1),
    (80.0, 0.1),
    (1100.0, 0.1),
    (1300.0, 0.1),
];

#[test]
fn six_channels_keep_the_voice_whatever_their_layout_says() {
    let root = tempfile::tempdir().unwrap();
    let half = FRAC_1_SQRT_2;
    for mask in [0x3F, 0x60F, 0, 0x3] {
        let source = root.path().join(format!("{mask}.wav"));
        wave(&source, 48_000, 3.0, &SIX, mask);
        let behind = if mask == 0x60F { 0.5 } else { half };
        for (channels, expected) in [
            (
                "stereo",
                vec![
                    [1.0, 0.0, half, 0.0, half, 0.0],
                    [0.0, 1.0, half, 0.0, 0.0, half],
                ],
            ),
            ("mono", vec![[half, half, 1.0, 0.0, behind, behind]]),
        ] {
            let output = root.path().join(format!("{mask}-{channels}.wav"));
            let options = json!({"mode": "audio", "channels": channels});
            render(&source, 0.0, 1.0, &options, &output);
            let sound = read(&output);
            for (channel, gains) in expected.iter().enumerate() {
                for ((frequency, level), gain) in SIX.iter().zip(gains) {
                    let (amp, _) = sound.tone(channel, *frequency, 0.0);
                    assert!(
                        (amp - level * gain).abs() < 1e-3,
                        "mask {mask:#x} {channels} channel {channel}: {frequency} Hz at {amp}"
                    );
                }
            }
        }
    }
}

#[test]
fn aac_surrounds_count_as_side_surrounds() {
    let root = tempfile::tempdir().unwrap();
    let wav = root.path().join("six.wav");
    wave(&wav, 48_000, 3.0, &SIX, 0x3F);
    let source = root.path().join("six.m4a");
    let spec = Spec {
        container: Container::Lossy(Codec::M4a),
        depth: Depth::I16,
        kbps: Some(384),
    };
    let mut writer = Writer::create(&source, spec, 48_000, 6).unwrap();
    writer.write(&read(&wav).samples).unwrap();
    writer.finish().unwrap();
    let output = root.path().join("mono.wav");
    let options = json!({"mode": "audio", "channels": "mono"});
    render(&source, 0.0, 1.0, &options, &output);
    let sound = read(&output);
    let half = FRAC_1_SQRT_2;
    for ((frequency, level), gain) in SIX.iter().zip([half, half, 1.0, 0.0, 0.5, 0.5]) {
        let (amp, _) = sound.tone(0, *frequency, 0.0);
        assert!((amp - level * gain).abs() < 2e-3, "{frequency} Hz at {amp}");
    }
}

#[test]
fn resampling_is_at_least_as_clean_as_studio() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("tone.wav");
    let output = root.path().join("out.wav");
    let mut failures = Vec::new();
    for (from, to, frequency, least, most) in [
        (48_000, 44_100, 1_000.0, -0.01, 0.01),
        (48_000, 44_100, 18_000.0, -0.9, 0.1),
        (48_000, 44_100, 20_000.0, -6.8, 0.1),
        (48_000, 44_100, 23_000.0, f64::NEG_INFINITY, -41.0),
        (48_000, 96_000, 18_000.0, -0.05, 0.1),
        (44_100, 48_000, 18_000.0, -0.7, 0.1),
        (44_100, 96_000, 18_000.0, -0.7, 0.1),
        (96_000, 48_000, 40_000.0, f64::NEG_INFINITY, -41.0),
    ] {
        wave(
            &source,
            from,
            3.0,
            &[(frequency, 0.5), (frequency, 0.25)],
            0x3,
        );
        let options = json!({"mode": "audio", "sample_rate": to.to_string(), "overwrite": true});
        render(&source, 0.0, 1.0, &options, &output);
        let sound = read(&output);
        let at = |seconds: f64| (seconds * f64::from(to)).round() as usize;
        let window = &sound.channel(0)[at(WINDOW.0)..at(WINDOW.1)];
        let power = window.iter().map(|sample| sample * sample).sum::<f64>() / window.len() as f64;
        let level = db(power.sqrt() / (0.5 * FRAC_1_SQRT_2));
        println!("{from} to {to}: {frequency} Hz {level:.2} dB");
        if !(least..=most).contains(&level) {
            failures.push(format!("{from} to {to}: {frequency} Hz at {level:.2} dB"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn sped_up_sound_follows_the_rate_and_channels() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("tone.wav");
    wave(&source, 48_000, 3.0, &[(440.0, 0.5), (880.0, 0.25)], 0x3);
    let output = root.path().join("fast.aiff");
    let options = json!({"mode": "audio", "sample_rate": "44100", "channels": "mono"});
    render(&source, 0.0, 1.25, &options, &output);
    let sound = read(&output);
    assert_eq!(
        (sound.rate, sound.channels, sound.frames()),
        (44_100, 1, 132_300)
    );
    let (low, _) = sound.tone(0, 440.0, 0.0);
    let (high, _) = sound.tone(0, 880.0, 0.0);
    assert!(db(low / (0.5 * FRAC_1_SQRT_2)).abs() < 0.5, "{low}");
    assert!(db(high / (0.25 * FRAC_1_SQRT_2)).abs() < 0.5, "{high}");
    assert!(sound.peak(2.1, 3.0) < 1e-3);
}

#[test]
fn pcm_sound_needs_a_mov() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("tone.wav");
    wave(&source, 48_000, 0.1, &[(440.0, 0.5)], 0x4);
    let plan = json!({
        "version": 1,
        "canvas": {"width": 64, "height": 36, "fps": {"num": 30, "den": 1}, "frames": 3},
        "sources": [{"id": "sound", "path": source, "kind": "audio"}],
        "audio": [{"source": "sound", "start": 0}],
    });
    let args = json!({
        "plan": plan.to_string(), "audio_codec": "pcm", "output": root.path().join("out.mp4"),
    });
    let error = run(args.as_object().cloned().unwrap()).unwrap_err();
    assert!(error.to_string().contains(".mov"), "{error}");
}

#[test]
fn picture_times_stay_exact_whatever_the_sound_rate() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("tone.wav");
    wave(&source, 48_000, 3.0, &[(440.0, 0.5)], 0x4);
    let frames = 31u64;
    for (num, den) in [
        (24_000u64, 1_001u64),
        (30_000, 1_001),
        (30, 1),
        (60_000, 1_001),
        (60, 1),
    ] {
        for (rate, codec, ext) in [
            (None, "aac", "mp4"),
            (Some(44_100), "aac", "mp4"),
            (Some(48_000), "aac", "mp4"),
            (Some(96_000), "aac", "mp4"),
            (Some(44_100), "pcm", "mov"),
            (Some(48_000), "pcm", "mov"),
            (Some(96_000), "pcm", "mov"),
        ] {
            let name = format!("{num}-{den}-{rate:?}-{codec}.{ext}");
            let output = root.path().join(&name);
            let audio = if rate.is_some() {
                json!([{"source": "sound", "start": 0}])
            } else {
                json!([])
            };
            let plan = json!({
                "version": 2,
                "canvas": {"width": 64, "height": 36, "fps": {"num": num, "den": den}, "frames": frames},
                "sources": [{"id": "sound", "path": source, "kind": "audio"}],
                "audio": audio,
            });
            let args = json!({
                "plan": plan.to_string(), "output": output, "audio_codec": codec,
                "sample_rate": rate.unwrap_or(48_000u32).to_string(),
            });
            run(args.as_object().cloned().unwrap()).unwrap();
            let movie = mp4::read(&output).unwrap();
            assert_eq!(movie.timescale, rate.unwrap_or(1_000), "{name}");
            let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
            let scale = i128::from(track.timescale);
            let mut decoded = 0i128;
            let mut shown: Vec<i128> = track
                .samples
                .iter()
                .map(|sample| {
                    let time = decoded + i128::from(sample.cts) - i128::from(track.edit.media_time);
                    decoded += i128::from(sample.duration);
                    time
                })
                .collect();
            shown.sort_unstable();
            assert_eq!(shown.len() as u64, frames, "{name}");
            for (index, time) in shown.iter().enumerate() {
                assert_eq!(
                    time * i128::from(num),
                    index as i128 * i128::from(den) * scale,
                    "{name}: frame {index}"
                );
            }
            let clock = i128::from(movie.timescale);
            let end = i128::from(frames * den);
            for length in [track.edit.duration.unwrap(), movie.duration] {
                let length = i128::from(length) * i128::from(num);
                assert!(length >= end * clock, "{name}: ends before the last frame");
            }
            let picture = i128::from(track.edit.duration.unwrap()) * i128::from(num);
            assert!(picture < end * clock + i128::from(num), "{name}: runs on");
        }
    }
}

#[test]
fn aac_sound_carries_the_roll_group_apple_decoders_need() {
    let root = tempfile::tempdir().unwrap();
    let tone = root.path().join("tone.wav");
    wave(&tone, 48_000, 3.0, &[(440.0, 0.5)], 0x4);
    let output = root.path().join("out.mp4");
    let plan = json!({
        "version": 1,
        "canvas": { "width": 64, "height": 64, "fps": { "num": 60, "den": 1 }, "frames": 63, "background": "#000000" },
        "sources": [{ "id": "tone", "path": tone, "kind": "audio" }],
        "clips": [],
        "audio": [{ "source": "tone", "start": 0, "duration": 1.05 }],
    });
    let args = json!({ "plan": plan.to_string(), "output": output });
    run(args.as_object().cloned().unwrap()).unwrap();
    let movie = mp4::read(&output).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
    let table = track.node.find(&[b"mdia", b"minf", b"stbl"]).unwrap();
    let description = table.child(*b"sgpd").expect("a roll description");
    assert_eq!(&description.payload[4..8], b"roll");
    assert_eq!(description.payload[16..18], (-1i16).to_be_bytes());
    let groups = table.child(*b"sbgp").expect("a roll group");
    assert_eq!(
        u32::from_be_bytes(groups.payload[12..16].try_into().unwrap()) as usize,
        track.samples.len()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn apples_decoder_keeps_every_sample_and_the_start_of_aac_sound() {
    let root = tempfile::tempdir().unwrap();
    let tone = root.path().join("tone.wav");
    wave(&tone, 48_000, 3.0, &[(440.0, 0.5)], 0x4);
    let output = root.path().join("out.mp4");
    let plan = json!({
        "version": 1,
        "canvas": { "width": 64, "height": 64, "fps": { "num": 60, "den": 1 }, "frames": 63, "background": "#000000" },
        "sources": [{ "id": "tone", "path": tone, "kind": "audio" }],
        "clips": [],
        "audio": [{ "source": "tone", "start": 0, "duration": 1.05 }],
    });
    let args = json!({ "plan": plan.to_string(), "output": output });
    run(args.as_object().cloned().unwrap()).unwrap();
    let decoded = root.path().join("apple.wav");
    let status = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", "LEI16"])
        .args([&output, &decoded])
        .status()
        .unwrap();
    assert!(status.success());
    let reader = hound::WavReader::open(&decoded).unwrap();
    let channels = usize::from(reader.spec().channels);
    let samples: Vec<i16> = reader.into_samples().map(Result::unwrap).collect();
    assert_eq!(samples.len() / channels, 50_400);
    let start = samples
        .chunks(channels)
        .position(|frame| frame[0].unsigned_abs() > 4_000)
        .unwrap();
    assert!(start.abs_diff(24_000) < 100, "the tone starts at {start}");
}
