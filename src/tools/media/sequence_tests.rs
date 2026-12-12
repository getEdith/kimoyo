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
    let picture = |movie: &super::super::mp4::Movie| {
        movie
            .tracks
            .iter()
            .find(|track| track.is_video())
            .unwrap()
            .samples
            .len()
    };
    assert_eq!(picture(&looped), picture(&source) * 3);
    let sound = |movie: &super::super::mp4::Movie| {
        movie
            .tracks
            .iter()
            .find(|track| track.is_audio())
            .unwrap()
            .presented_seconds(movie.timescale)
    };
    assert!(
        (sound(&looped) - sound(&source) * 3.0).abs() < 0.03,
        "{}",
        sound(&looped)
    );
}

#[test]
fn looped_aac_sound_is_exactly_count_times_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("clip.mp4");
    super::super::h264_fixture(&input);
    let blip = dir.path().join("blip.wav");
    let rate = 48_000u32;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&blip, spec).unwrap();
    for index in 0..(rate as usize * 2) {
        let at = index as f64 / f64::from(rate);
        let value = if at < 0.5 {
            (std::f64::consts::TAU * 440.0 * at).sin() * 0.5
        } else {
            0.0
        };
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
    let scored_tool = super::super::soundtrack::tools()
        .into_iter()
        .find(|tool| tool.name == "video-add-audio")
        .unwrap();
    let scored_path = dir.path().join("scored.mp4");
    let map = json!({ "input": input, "audio": blip, "output": scored_path })
        .as_object()
        .cloned()
        .unwrap();
    (scored_tool.run)(&validate(scored_tool.params, map).unwrap()).unwrap();
    let decoded = |path: &Path| {
        let mut source = super::super::decode::Source::open(path).unwrap();
        let mut samples = Vec::new();
        while let Some(block) = source.next_block().unwrap() {
            samples.extend_from_slice(block);
        }
        (samples, f64::from(source.rate), source.channels)
    };
    let (once, once_rate, once_channels) = decoded(&scored_path);
    let single = once.len() as f64 / once_rate / once_channels as f64;
    let out = ok(
        "video-loop",
        json!({ "input": scored_path, "count": 2, "output": dir.path().join("twice.mp4") }),
    );
    assert_eq!(out.data["re_encoded"], "audio");
    let (twice, twice_rate, channels) = decoded(&out.files[0]);
    let length = twice.len() as f64 / twice_rate / channels as f64;
    assert!((length - single * 2.0).abs() < 0.03, "{length} vs {single}");
    let loudness = |from: f64, to: f64| {
        let frame = |at: f64| ((at * twice_rate) as usize * channels).min(twice.len());
        let slice = &twice[frame(from)..frame(to)];
        (slice
            .iter()
            .map(|value| f64::from(*value).powi(2))
            .sum::<f64>()
            / slice.len() as f64)
            .sqrt()
    };
    let second = single;
    assert!(
        loudness(second + 0.1, second + 0.4) > 0.2,
        "{}",
        loudness(second + 0.1, second + 0.4)
    );
    assert!(
        loudness(second - 0.4, second - 0.1) < 0.01,
        "{}",
        loudness(second - 0.4, second - 0.1)
    );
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

#[test]
fn each_looped_copy_keeps_its_silence_after_a_short_soundtrack() {
    let dir = tempfile::tempdir().unwrap();
    let clip = super::super::soundtrack::tests::short_sound_clip(dir.path(), 1.0);
    let out = ok(
        "video-loop",
        json!({ "input": clip, "count": 2, "output": dir.path().join("twice.mp4") }),
    );
    let mut source = super::super::decode::Source::open(&out.files[0]).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    let rate = f64::from(source.rate);
    let channels = source.channels;
    let length = samples.len() as f64 / rate / channels as f64;
    assert!((length - 5.12).abs() < 0.06, "{length}");
    let loudness = |from: f64, to: f64| {
        let frame = |at: f64| ((at * rate) as usize * channels).min(samples.len());
        let slice = &samples[frame(from)..frame(to)];
        (slice
            .iter()
            .map(|value| f64::from(*value).powi(2))
            .sum::<f64>()
            / slice.len() as f64)
            .sqrt()
    };
    assert!(loudness(1.3, 2.4) < 0.01, "{}", loudness(1.3, 2.4));
    assert!(loudness(2.7, 3.3) > 0.2, "{}", loudness(2.7, 3.3));
}
