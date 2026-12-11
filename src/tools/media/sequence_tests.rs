use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::h264::Clip;
use super::super::video::{open_movie, tests::fixture};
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

fn seconds(path: &Path) -> f64 {
    let movie = open_movie(path).unwrap();
    movie
        .tracks
        .iter()
        .map(|track| track.presented_seconds(movie.timescale))
        .fold(0.0, f64::max)
}

#[test]
fn loops_repeat_every_track() {
    let dir = tempfile::tempdir().unwrap();
    let clip = fixture(dir.path());
    let out = ok(
        "video-loop",
        json!({ "input": clip, "count": 3, "output": dir.path().join("loop.mov") }),
    );
    assert_eq!(out.data["loops"], 3);
    assert_eq!(out.data["tracks"], 2);
    assert!((seconds(&out.files[0]) - 9.0).abs() < 0.05, "{}", out.data);
    let source = open_movie(&clip).unwrap();
    let looped = open_movie(&out.files[0]).unwrap();
    for (before, after) in source.tracks.iter().zip(&looped.tracks) {
        assert_eq!(after.samples.len(), before.samples.len() * 3);
    }
}

#[test]
fn a_looped_h264_clip_still_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("clip.mp4");
    super::super::h264_fixture(&input);
    let frames = Clip::open(&input).unwrap().order.len();
    let out = ok(
        "video-loop",
        json!({ "input": input, "count": 2, "output": dir.path().join("twice.mp4") }),
    );
    let looped = Clip::open(&out.files[0]).unwrap();
    assert_eq!(looped.order.len(), frames * 2);
}

#[test]
fn time_mode_cuts_at_each_segment() {
    let dir = tempfile::tempdir().unwrap();
    let clip = fixture(dir.path());
    let out = ok(
        "video-split",
        json!({ "input": clip, "segment": 1, "output": dir.path().join("parts") }),
    );
    assert_eq!(out.files.len(), 3, "{}", out.data);
    for (index, part) in out.files.iter().enumerate() {
        assert!(part.ends_with(format!("parts/clip-{:03}.mov", index + 1)));
        assert!((seconds(part) - 1.0).abs() < 0.05, "{}", part.display());
    }
    assert_eq!(out.data["ranges"][1]["start"], 1.0);
    assert!(out.data.get("warnings").is_none());
}

#[test]
fn keyframe_boundaries_never_share_frames() {
    let dir = tempfile::tempdir().unwrap();
    let clip = fixture(dir.path());
    let out = ok(
        "video-split",
        json!({ "input": clip, "mode": "parts", "parts": 4, "output": dir.path().join("q") }),
    );
    let ranges = out.data["ranges"].as_array().unwrap();
    assert_eq!(ranges.len(), 3, "{}", out.data);
    for pair in ranges.windows(2) {
        assert_eq!(pair[0]["end"], pair[1]["start"]);
    }
    assert!(
        out.data["warnings"][0]
            .as_str()
            .unwrap()
            .contains("instead of 4")
    );
    let exact = ok(
        "video-split",
        json!({ "input": clip, "mode": "parts", "parts": 4, "boundaries": "exact", "output": dir.path().join("e") }),
    );
    assert_eq!(exact.files.len(), 4);
    assert_eq!(exact.data["ranges"][1]["start"], 0.75);
}

#[test]
fn split_and_loop_refuse_bad_targets() {
    let dir = tempfile::tempdir().unwrap();
    let clip = fixture(dir.path());
    let error = run("video-split", json!({ "input": clip, "output": clip })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
    let error = run("video-loop", json!({ "input": clip, "output": clip })).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
    let missing = run(
        "video-loop",
        json!({ "input": dir.path().join("missing.mov") }),
    );
    assert!(missing.is_err_and(|error| ErrorKind::of(&error).is_clean()));
}

#[test]
fn at_mode_cuts_at_the_given_times() {
    let dir = tempfile::tempdir().unwrap();
    let clip = fixture(dir.path());
    let out = ok(
        "video-split",
        json!({ "input": clip, "mode": "at", "times": ["2", "0:01"], "boundaries": "exact", "output": dir.path().join("at") }),
    );
    assert_eq!(out.files.len(), 3, "{}", out.data);
    assert_eq!(out.data["ranges"][1]["start"], 1.0);
    assert_eq!(out.data["ranges"][2]["start"], 2.0);
    let error = run(
        "video-split",
        json!({ "input": clip, "mode": "at", "times": ["soon"] }),
    )
    .unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
}
