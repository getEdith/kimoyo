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
