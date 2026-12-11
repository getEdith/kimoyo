use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::h264::Clip;
use super::tools;
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap_or_else(|error| panic!("{name}: {error:#}"))
}

fn tone(path: &Path, freq: f64, seconds: f64, amplitude: f32) {
    let rate = 44_100u32;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let frames = (seconds * f64::from(rate)) as usize;
    for index in 0..frames {
        let value = (std::f64::consts::TAU * freq * index as f64 / f64::from(rate)).sin()
            * f64::from(amplitude);
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

fn audio_of(path: &Path) -> (f64, f64) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    let frames = samples.len() / source.channels;
    let middle = &samples[samples.len() / 4..samples.len() * 3 / 4];
    let rms = (middle
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / middle.len() as f64)
        .sqrt();
    (frames as f64 / f64::from(source.rate), rms)
}

fn video(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    super::super::h264_fixture(&path);
    path
}

#[test]
fn replacing_the_soundtrack_fits_the_video_and_keeps_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let frames = Clip::open(&clip).unwrap().order.len();
    let music = dir.path().join("music.wav");
    tone(&music, 440.0, 5.0, 0.5);
    let out = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": music, "output": dir.path().join("scored.mp4") }),
    );
    assert_eq!(out.data["mode"], "replace");
    assert_eq!(Clip::open(&out.files[0]).unwrap().order.len(), frames);
    let (seconds, rms) = audio_of(&out.files[0]);
    assert!((seconds - 2.56).abs() < 0.1, "{seconds}");
    assert!((rms - 0.5 / 2f64.sqrt()).abs() < 0.05, "{rms}");
}

#[test]
fn volume_scales_the_sound_and_mixing_adds_both() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let first = dir.path().join("a.wav");
    let second = dir.path().join("b.wav");
    tone(&first, 440.0, 3.0, 0.4);
    tone(&second, 1_000.0, 3.0, 0.4);
    let scored = ok(
        "video-add-audio",
        json!({ "input": clip, "audio": first, "output": dir.path().join("a.mp4") }),
    );
    let (_, loud) = audio_of(&scored.files[0]);
    let quiet = ok(
        "video-volume",
        json!({ "input": scored.files[0], "volume_db": -12, "output": dir.path().join("q.mp4") }),
    );
    let (_, soft) = audio_of(&quiet.files[0]);
    assert!((soft / loud - 0.251).abs() < 0.03, "{soft} / {loud}");
    let mixed = ok(
        "video-add-audio",
        json!({ "input": scored.files[0], "audio": second, "mode": "mix", "output": dir.path().join("m.mp4") }),
    );
    assert_eq!(mixed.data["mode"], "mix");
    let (_, both) = audio_of(&mixed.files[0]);
    assert!((both - loud * 2f64.sqrt()).abs() < 0.05, "{both} vs {loud}");
}

#[test]
fn a_still_picture_and_audio_become_a_video() {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("song.wav");
    tone(&song, 330.0, 1.5, 0.3);
    let cover = dir.path().join("cover.png");
    image::RgbImage::from_pixel(301, 201, image::Rgb([200, 40, 40]))
        .save(&cover)
        .unwrap();
    let out = ok(
        "audio-to-video",
        json!({ "input": song, "image": cover, "output": dir.path().join("song.mp4") }),
    );
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (300, 200));
    assert_eq!(clip.order.len(), 3);
    assert!((clip.duration() - 1.5).abs() < 0.05, "{}", clip.duration());
    let (seconds, _) = audio_of(&out.files[0]);
    assert!((seconds - 1.5).abs() < 0.1, "{seconds}");
    let lumas: Vec<u8> = super::super::frames::decode_frames(&clip, &clip.order, &|_, frames| {
        let mut values = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            values.push(picture.y[picture.width * 100 + 150]);
        }
        Ok(values)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect();
    assert_ne!(lumas.len(), 0);
    assert!(
        lumas.iter().all(|luma| (i32::from(*luma) - 80).abs() < 8),
        "{lumas:?}"
    );
}

#[test]
fn tools_refuse_what_they_cannot_do() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let error = run("video-volume", json!({ "input": clip, "volume_db": 3 })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Unsupported);
    let error = run(
        "video-add-audio",
        json!({ "input": clip, "audio": clip, "output": clip }),
    )
    .unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
}
