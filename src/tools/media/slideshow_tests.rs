use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::h264::Clip;
use super::{Plan, tools};
use crate::output::Output;
use crate::spec::validate;

fn run(args: Value) -> anyhow::Result<Output> {
    let tool = tools()
        .into_iter()
        .find(|tool| tool.name == "images-to-video")
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(args: Value) -> Output {
    run(args).unwrap_or_else(|error| panic!("images-to-video: {error:#}"))
}

fn picture(path: &Path, width: u32, height: u32, color: [u8; 3]) {
    image::RgbImage::from_pixel(width, height, image::Rgb(color))
        .save(path)
        .unwrap();
}

fn tone(path: &Path, seconds: f64, channels: u16) {
    let rate = 44_100u32;
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for index in 0..(seconds * f64::from(rate)) as usize {
        let value = (std::f64::consts::TAU * 440.0 * index as f64 / f64::from(rate)).sin() * 0.4;
        for _ in 0..channels {
            writer.write_sample((value * 32_767.0) as i16).unwrap();
        }
    }
    writer.finalize().unwrap();
}

fn audio(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

fn rms(samples: &[f32]) -> f64 {
    (samples
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / samples.len().max(1) as f64)
        .sqrt()
}

fn lumas(clip: &Clip, x: usize, y: usize) -> Vec<u8> {
    super::super::frames::decode_frames(clip, &clip.order, &|_, frames| {
        let mut values = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            values.push(picture.y[picture.width * y + x]);
        }
        Ok(values)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[test]
fn the_plan_matches_studios_xfade_chain() {
    let plan = Plan::new(3, 1.5, None).unwrap();
    assert!((plan.fade - 0.5).abs() < 1e-9);
    assert!((plan.total - 3.5).abs() < 1e-9);
    assert_eq!(plan.at(0.0), (0, None));
    assert_eq!(plan.at(0.99), (0, None));
    let (from, to) = plan.at(1.25);
    assert_eq!(from, 0);
    let (next, progress) = to.unwrap();
    assert_eq!(next, 1);
    assert!((progress - 0.5).abs() < 1e-6);
    assert_eq!(plan.at(1.6), (1, None));
    assert_eq!(plan.at(3.49).0, 2);
    let long = Plan::new(2, 6.0, None).unwrap();
    assert!((long.fade - 1.0).abs() < 1e-9);
    let single = Plan::new(1, 2.0, Some(1.0)).unwrap();
    assert!(single.fade.abs() < 1e-9 && (single.total - 2.0).abs() < 1e-9);
    assert!(Plan::new(2, 1.0, Some(1.0)).is_err());
}

#[test]
fn three_pictures_with_crossfades_and_music_last_the_studio_length() {
    let dir = tempfile::tempdir().unwrap();
    let pictures: Vec<_> = (0..3)
        .map(|index| {
            let path = dir.path().join(format!("photo-{index}.png"));
            picture(&path, 300 + index * 50, 200, [40, 120, 200]);
            path
        })
        .collect();
    let music = dir.path().join("music.wav");
    tone(&music, 2.0, 1);
    let out = ok(json!({
        "input": pictures, "seconds": 1.5, "width": 1280, "height": 720,
        "audio": music, "output": dir.path().join("show.mp4"),
    }));
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (1280, 720));
    assert_eq!(clip.order.len(), 105);
    let bytes = std::fs::read(&out.files[0]).unwrap();
    let tag = b"nclx\x00\x01\x00\x01\x00\x01";
    assert!(
        bytes.windows(tag.len()).any(|window| window == tag),
        "the video is tagged as BT.709"
    );
    assert!((clip.duration() - 3.5).abs() < 0.05, "{}", clip.duration());
    let (rate, channels, samples) = audio(&out.files[0]);
    assert_eq!((rate, channels), (48_000, 2));
    let length = samples.len() as f64 / 2.0 / 48_000.0;
    assert!((length - 3.5).abs() < 0.05, "{length}");
    let middle = rms(&samples[48_000 * 2..48_000 * 2 + 9_600]);
    assert!(middle > 0.05, "the music plays in the middle: {middle}");
    let after_music = rms(&samples[(2.3 * 96_000.0) as usize..(2.6 * 96_000.0) as usize]);
    assert!(
        after_music < 0.01,
        "the short music is padded with silence: {after_music}"
    );
}

#[test]
fn long_music_is_trimmed_and_faded_out() {
    let dir = tempfile::tempdir().unwrap();
    let still = dir.path().join("still.png");
    picture(&still, 320, 240, [10, 200, 10]);
    let music = dir.path().join("long.wav");
    tone(&music, 10.0, 2);
    let out = ok(json!({
        "input": [still, still], "seconds": 2, "width": 320, "height": 240,
        "audio": music, "output": dir.path().join("faded.mp4"),
    }));
    let (_, _, samples) = audio(&out.files[0]);
    let length = samples.len() as f64 / 2.0 / 48_000.0;
    let total = 2.0 * 2.0 - 2.0 / 3.0;
    assert!((length - total).abs() < 0.05, "{length} vs {total}");
    let start = rms(&samples[..19_200]);
    let tail = rms(&samples[samples.len() - 4_800..]);
    assert!(start > 0.2 && tail < 0.03, "{start} then {tail}");
}

#[test]
fn a_cut_with_fill_and_a_single_picture() {
    let dir = tempfile::tempdir().unwrap();
    let pictures: Vec<_> = (0..3)
        .map(|index| {
            let path = dir.path().join(format!("p{index}.png"));
            picture(&path, 300, 200, [200, 30, 30]);
            path
        })
        .collect();
    let cut = ok(json!({
        "input": pictures, "seconds": 1, "crossfade": 0, "width": 1080, "height": 1080,
        "fit": "fill", "output": dir.path().join("cut.mp4"),
    }));
    let clip = Clip::open(&cut.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (1080, 1080));
    assert!((clip.duration() - 3.0).abs() < 0.05, "{}", clip.duration());
    assert!(
        clip.movie.tracks.iter().all(|track| !track.is_audio()),
        "no music means no sound track"
    );
    let single = ok(json!({
        "input": [pictures[0]], "seconds": 2, "width": 640, "height": 360,
        "output": dir.path().join("single.mp4"),
    }));
    let clip = Clip::open(&single.files[0]).unwrap();
    assert!((clip.duration() - 2.0).abs() < 0.05, "{}", clip.duration());
    assert_eq!(single.data["crossfade"], json!(0.0));
}

#[test]
fn the_crossfade_blends_from_one_picture_to_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let dark = dir.path().join("dark.png");
    let light = dir.path().join("light.png");
    picture(&dark, 320, 240, [20, 20, 20]);
    picture(&light, 320, 240, [235, 235, 235]);
    let out = ok(json!({
        "input": [dark, light], "seconds": 1.5, "fps": 10, "width": 320, "height": 240,
        "output": dir.path().join("fade.mp4"),
    }));
    let values = lumas(&Clip::open(&out.files[0]).unwrap(), 160, 120);
    assert_eq!(values.len(), 25);
    assert!(
        values[5] < 40,
        "the first picture before the fade: {values:?}"
    );
    assert!(values[10] < 40 && values[15] > 200, "{values:?}");
    assert!(
        values[11] < values[12] && values[12] < values[13] && values[13] < values[14],
        "{values:?}"
    );
    let middle = f64::from(values[12]);
    assert!(
        (middle - 125.0).abs() < 25.0,
        "halfway through the fade: {values:?}"
    );
}

#[test]
fn fitted_pictures_sit_on_the_background_and_filled_ones_cover_it() {
    let dir = tempfile::tempdir().unwrap();
    let tall = dir.path().join("tall.png");
    picture(&tall, 100, 400, [250, 250, 250]);
    let fitted = ok(json!({
        "input": [tall], "seconds": 1, "width": 640, "height": 360,
        "background": "#ff0000", "output": dir.path().join("fit.mp4"),
    }));
    let clip = Clip::open(&fitted.files[0]).unwrap();
    let corner = lumas(&clip, 8, 180);
    let centre = lumas(&clip, 320, 180);
    assert!(
        corner.iter().all(|value| (55..=70).contains(value)),
        "red background: {corner:?}"
    );
    assert!(
        centre.iter().all(|value| *value > 220),
        "the picture in the middle: {centre:?}"
    );
    let filled = ok(json!({
        "input": [tall], "seconds": 1, "width": 640, "height": 360, "fit": "fill",
        "background": "#ff0000", "output": dir.path().join("fill.mp4"),
    }));
    let corner = lumas(&Clip::open(&filled.files[0]).unwrap(), 8, 180);
    assert!(
        corner.iter().all(|value| *value > 220),
        "the picture covers the frame: {corner:?}"
    );
}

#[test]
fn a_crossfade_as_long_as_a_picture_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let still = dir.path().join("still.png");
    picture(&still, 64, 64, [0, 0, 0]);
    let error = run(json!({
        "input": [still, still], "seconds": 1, "crossfade": 1,
        "output": dir.path().join("bad.mp4"),
    }))
    .unwrap_err();
    assert!(format!("{error:#}").contains("crossfade"), "{error:#}");
}
