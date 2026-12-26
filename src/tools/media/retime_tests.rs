use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::frames::decode_frames;
use super::super::h264::{Clip, Picture};
use super::{place, tools};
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

fn video(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    super::super::h264_fixture(&path);
    path
}

fn pictures(path: &Path) -> Vec<Picture> {
    let clip = Clip::open(path).unwrap();
    let mut frames: Vec<(usize, Picture)> = decode_frames(&clip, &clip.order, &|_, frames| {
        let mut all = Vec::new();
        while let Some(frame) = frames.next()? {
            all.push(frame);
        }
        Ok(all)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect();
    let rank: std::collections::HashMap<usize, usize> = clip
        .order
        .iter()
        .enumerate()
        .map(|(at, index)| (*index, at))
        .collect();
    frames.sort_by_key(|(index, _)| rank[index]);
    frames.into_iter().map(|(_, picture)| picture).collect()
}

fn psnr(a: &Picture, b: &Picture) -> f64 {
    let error =
        a.y.iter()
            .zip(&b.y)
            .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
            .sum::<f64>()
            / a.y.len() as f64;
    if error == 0.0 {
        return 99.0;
    }
    10.0 * (255.0f64.powi(2) / error).log10()
}

#[test]
fn reversing_plays_every_frame_backwards_on_the_same_timeline() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let out = ok(
        "video-reverse",
        json!({ "input": clip, "output": dir.path().join("back.mp4") }),
    );
    let source = pictures(&clip);
    let back = pictures(&out.files[0]);
    assert_eq!(back.len(), source.len());
    for (at, picture) in back.iter().enumerate() {
        let mirror = &source[source.len() - 1 - at];
        assert!(
            psnr(picture, mirror) > 30.0,
            "frame {at}: {}",
            psnr(picture, mirror)
        );
    }
    let before = Clip::open(&clip).unwrap();
    let after = Clip::open(&out.files[0]).unwrap();
    assert!((after.duration() - before.duration()).abs() < 0.05);
    assert_eq!(out.data["audio"], "none");
}

#[test]
fn reversing_a_clip_with_b_frames_plays_it_backwards_in_display_order() {
    let dir = tempfile::tempdir().unwrap();
    let clip = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-h264.mp4");
    let reordered = Clip::open(&clip).unwrap();
    assert!(
        reordered
            .order
            .iter()
            .enumerate()
            .any(|(at, sample)| at != *sample),
        "the fixture has no B-frames"
    );
    let out = ok(
        "video-reverse",
        json!({ "input": clip, "output": dir.path().join("back.mp4") }),
    );
    let source = pictures(&clip);
    let back = pictures(&out.files[0]);
    assert_eq!(back.len(), source.len());
    for (at, picture) in back.iter().enumerate() {
        let mirror = &source[source.len() - 1 - at];
        let score = psnr(picture, mirror);
        assert!(score > 30.0, "frame {at}: {score}");
    }
}

#[test]
fn a_new_frame_rate_keeps_the_length_and_samples_the_right_frames() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let out = ok(
        "video-fps",
        json!({ "input": clip, "fps": 10, "output": dir.path().join("10.mp4") }),
    );
    let source = pictures(&clip);
    let slower = pictures(&out.files[0]);
    let before = Clip::open(&clip).unwrap();
    let after = Clip::open(&out.files[0]).unwrap();
    assert_eq!(slower.len(), (before.duration() * 10.0).round() as usize);
    assert!(
        (after.duration() - before.duration()).abs() < 0.1,
        "{}",
        after.duration()
    );
    let source_fps = before.order.len() as f64 / before.duration();
    for (slot, picture) in slower.iter().enumerate() {
        let wanted = ((slot as f64 / 10.0) * source_fps + 1e-6).floor() as usize;
        let near = psnr(picture, &source[wanted.min(source.len() - 1)]);
        assert!(near > 30.0, "slot {slot}: {near}");
    }
    let faster = ok(
        "video-fps",
        json!({ "input": clip, "fps": 50, "output": dir.path().join("50.mp4") }),
    );
    assert_eq!(
        faster.data["frames"],
        (before.duration() * 50.0).round() as usize
    );
}

#[test]
fn a_watermark_changes_only_its_corner() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let out = ok(
        "video-watermark",
        json!({ "input": clip, "text": "MARK", "size": 20, "opacity": 1.0, "output": dir.path().join("m.mp4") }),
    );
    assert_eq!(out.data["watermark"], "text");
    let source = pictures(&clip);
    let marked = pictures(&out.files[0]);
    assert_eq!(marked.len(), source.len());
    let (width, height) = (marked[0].width, marked[0].height);
    let mark = (
        out.data["mark_width"].as_u64().unwrap() as usize,
        out.data["mark_height"].as_u64().unwrap() as usize,
    );
    let (x, y) = place("bottom-right", (width, height), mark);
    let largest = |left: usize, top: usize, w: usize, h: usize| -> i32 {
        let mut most = 0;
        for row in top..(top + h).min(height) {
            for column in left..(left + w).min(width) {
                let at = row * width + column;
                most = most.max((i32::from(marked[5].y[at]) - i32::from(source[5].y[at])).abs());
            }
        }
        most
    };
    let inside = largest(x, y, mark.0, mark.1);
    let outside = largest(0, 0, 40, 20);
    assert!(inside > 60, "inside {inside}");
    assert!(outside < 25, "outside {outside}");
}

#[test]
fn watermark_needs_exactly_one_mark() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let regular = ok(
        "video-watermark",
        json!({ "input": clip, "text": "thin", "weight": "regular", "output": dir.path().join("r.mp4") }),
    );
    assert_eq!(regular.files.len(), 1);
    let neither = run("video-watermark", json!({ "input": clip })).unwrap_err();
    assert_eq!(ErrorKind::of(&neither), ErrorKind::Invalid);
    let both = run(
        "video-watermark",
        json!({ "input": clip, "text": "a", "image": clip }),
    )
    .unwrap_err();
    assert_eq!(ErrorKind::of(&both), ErrorKind::Invalid);
}

fn phone(dir: &Path) -> PathBuf {
    let clip = video(dir);
    let rotate = super::super::video::tools()
        .into_iter()
        .find(|tool| tool.name == "video-rotate")
        .unwrap();
    let path = dir.join("phone.mp4");
    let map = json!({ "input": clip, "rotate": "90", "output": path })
        .as_object()
        .cloned()
        .unwrap();
    (rotate.run)(&validate(rotate.params, map).unwrap()).unwrap();
    path
}

fn video_rotation(path: &Path) -> i64 {
    let movie = super::super::video::open_movie(path).unwrap();
    movie
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap()
        .rotation()
}

#[test]
fn reencoding_a_phone_clip_bakes_in_its_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let phone = phone(dir.path());
    assert_eq!(video_rotation(&phone), 90);
    let upright = pictures(&phone);
    let (width, height) = (upright[0].width, upright[0].height);
    assert!(height > width, "{width}x{height}");
    let runs = [
        (
            "video-fps",
            json!({ "input": phone, "fps": 12, "output": dir.path().join("fps.mp4") }),
        ),
        (
            "video-reverse",
            json!({ "input": phone, "output": dir.path().join("back.mp4") }),
        ),
        (
            "video-watermark",
            json!({ "input": phone, "text": "mark", "output": dir.path().join("mark.mp4") }),
        ),
    ];
    for (name, args) in runs {
        let out = ok(name, args);
        assert_eq!(video_rotation(&out.files[0]), 0, "{name}");
        let frames = pictures(&out.files[0]);
        assert_eq!(
            (frames[0].width, frames[0].height),
            (width & !1, height & !1),
            "{name}"
        );
        let expected = if name == "video-reverse" {
            upright.last().unwrap()
        } else {
            &upright[0]
        };
        let score = psnr(&frames[0].clone().scaled(width, height).unwrap(), expected);
        assert!(score > 25.0, "{name}: {score}");
    }
}

fn sound(path: &Path, seconds: f64, loud: (f64, f64)) {
    use super::super::decode::Source;
    use super::super::encode::{Container, Depth, Spec, Writer};
    use super::super::lossy::Codec;
    let rate = 48_000u32;
    let wav = path.with_extension("wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&wav, spec).unwrap();
    for index in 0..(seconds * f64::from(rate)) as usize {
        let at = index as f64 / f64::from(rate);
        let value = if at >= loud.0 && at < loud.1 {
            (std::f64::consts::TAU * 440.0 * at).sin() * 0.5
        } else {
            0.0
        };
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
    let mut source = Source::open(&wav).unwrap();
    let spec = Spec {
        container: Container::Lossy(Codec::M4a),
        depth: Depth::I16,
        kbps: Some(128),
    };
    let mut encoder = Writer::create(path, spec, source.rate, source.channels).unwrap();
    while let Some(block) = source.next_block().unwrap() {
        encoder.write(block).unwrap();
    }
    encoder.finish().unwrap();
}

#[test]
fn reversing_keeps_the_sound_under_the_picture_and_mirrors_it() {
    use super::super::decode::Source;
    use super::super::soundtrack::{aac_track, next_id, picture_tracks};
    use super::super::video::{copied_ftyp, open_movie, remux};
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path());
    let music = dir.path().join("long.m4a");
    sound(&music, 4.0, (2.0, 2.3));
    let movie = open_movie(&clip).unwrap();
    let mut tracks = picture_tracks(&movie);
    tracks.push(aac_track(&music, 1, next_id(&movie), movie.timescale).unwrap());
    let long = dir.path().join("long.mp4");
    remux(
        &[&clip, &music],
        &long,
        &movie,
        copied_ftyp(&movie, &long),
        &tracks,
        &[],
    )
    .unwrap();
    let out = ok(
        "video-reverse",
        json!({ "input": long, "output": dir.path().join("back.mp4") }),
    );
    assert_eq!(out.data["audio"], "reversed");
    let mut source = Source::open(&out.files[0]).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    let rate = f64::from(source.rate);
    let channels = source.channels;
    let length = samples.len() as f64 / rate / channels as f64;
    assert!((length - 2.56).abs() < 0.06, "{length}");
    let window = |from: f64, to: f64| {
        let frame = |at: f64| ((at * rate) as usize * channels).min(samples.len());
        let slice = &samples[frame(from)..frame(to)];
        (slice
            .iter()
            .map(|value| f64::from(*value).powi(2))
            .sum::<f64>()
            / slice.len() as f64)
            .sqrt()
    };
    assert!(window(0.32, 0.5) > 0.2, "{}", window(0.32, 0.5));
    assert!(window(0.7, 2.4) < 0.01, "{}", window(0.7, 2.4));
}
