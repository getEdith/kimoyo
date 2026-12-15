use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::decode::Source;
use super::h264::{Clip, Frames, Picture};
use super::{demux, mp4};
use crate::output::Output;
use crate::spec::{Unsupported, validate};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map)?)
}

fn pictures(path: &Path) -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 2, false).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            let Picture { y, u, v, .. } = picture;
            out.push((y, u, v));
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn sound(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

#[test]
fn transport_and_program_streams_decode_like_their_matroska_remux() {
    let cases = [
        ("tiny-mpeg2.ts", "tiny-mpeg2-ref.mkv", "MPEG-TS", "MP2"),
        ("tiny-h264.m2ts", "tiny-h264-ref.mkv", "MPEG-TS", "AC-3"),
        ("tiny-hevc.ts", "tiny-hevc-ref.mkv", "MPEG-TS", "AAC"),
        (
            "tiny-programs.ts",
            "tiny-programs-ref.mkv",
            "MPEG-TS",
            "MP2",
        ),
        ("tiny-mpeg1.mpg", "tiny-mpeg1-ref.mkv", "MPEG-PS", "MP2"),
        ("tiny-ac3.vob", "tiny-ac3-ref.mkv", "MPEG-PS", "AC-3"),
    ];
    for (name, reference, container, audio) in cases {
        let path = fixture(name);
        let movie = demux::open(&path).unwrap();
        assert_eq!(movie.container, Some(container), "{name}");
        let labels: Vec<_> = movie
            .tracks
            .iter()
            .filter_map(|track| track.source_codec.clone())
            .collect();
        assert!(
            labels.iter().any(|label| label == audio),
            "{name}: {labels:?}"
        );
        let ours = pictures(&path);
        assert_eq!(ours.len(), 15, "{name}");
        assert!(
            ours == pictures(&fixture(reference)),
            "{name} pictures differ from the remux"
        );
        let (rate, channels, samples) = sound(&path);
        let (reference_rate, reference_channels, expected) = sound(&fixture(reference));
        assert_eq!(
            (rate, channels),
            (reference_rate, reference_channels),
            "{name}"
        );
        assert_eq!(samples.len(), expected.len(), "{name}");
        assert!(samples == expected, "{name} sound differs from the remux");
    }
}

#[test]
fn timestamp_jumps_and_wraps_keep_one_continuous_timeline() {
    for (name, frames, seconds) in [("tiny-jump.ts", 20, 0.8), ("tiny-wrap.ts", 15, 0.6)] {
        let path = fixture(name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.order.len(), frames, "{name}");
        assert!(
            (clip.duration() - seconds).abs() < 0.05,
            "{name}: {}",
            clip.duration()
        );
        assert_eq!(pictures(&path).len(), frames, "{name}");
        let movie = demux::open(&path).unwrap();
        let audio = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
        let length: u64 = audio
            .samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum();
        let audio_seconds = length as f64 / f64::from(audio.timescale);
        assert!(
            (audio_seconds - seconds).abs() < 0.1,
            "{name}: {audio_seconds}"
        );
    }
}

#[test]
fn dvd_lpcm_decodes_exactly() {
    let (rate, channels, samples) = sound(&fixture("tiny-lpcm.vob"));
    assert_eq!((rate, channels), (48_000, 1));
    let expected = std::fs::read(fixture("tiny-lpcm.raw")).unwrap();
    let expected: Vec<f32> = expected
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32_768.0)
        .collect();
    assert_eq!(samples.len(), expected.len());
    assert!(
        samples
            .iter()
            .zip(&expected)
            .all(|(decoded, reference)| (decoded - reference).abs() < 1e-6)
    );
}

#[test]
fn converting_copies_compressed_sound_and_re_encodes_lpcm_for_mp4() {
    let dir = tempfile::tempdir().unwrap();
    for (name, reference, kind, note) in [
        ("tiny-mpeg2.ts", "tiny-mpeg2-ref.mkv", *b"mp4a", "copied"),
        ("tiny-h264.m2ts", "tiny-h264-ref.mkv", *b"ac-3", "copied"),
        ("tiny-hevc.ts", "tiny-hevc-ref.mkv", *b"mp4a", "copied"),
        ("tiny-ac3.vob", "tiny-ac3-ref.mkv", *b"ac-3", "copied"),
        ("tiny-lpcm.vob", "", *b"mp4a", "re-encoded"),
    ] {
        let target = dir.path().join(format!("{name}.mp4"));
        let output = run(
            "video-converter",
            json!({ "input": fixture(name), "output": target }),
        )
        .unwrap();
        assert_eq!(output.data["audio"], json!(note), "{name}");
        let movie = mp4::read(&target).unwrap();
        let audio = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
        assert_eq!(audio.codec, kind, "{name}");
        if !reference.is_empty() {
            assert!(sound(&target).2 == sound(&fixture(reference)).2, "{name}");
        }
    }
}

#[test]
fn lossless_tools_refuse_transport_streams_and_point_to_the_converter() {
    let dir = tempfile::tempdir().unwrap();
    let error = run(
        "video-trim",
        json!({ "input": fixture("tiny-mpeg2.ts"), "start": 0.2, "output": dir.path().join("cut.mp4") }),
    )
    .unwrap_err();
    assert!(error.downcast_ref::<Unsupported>().is_some(), "{error:#}");
    let message = error.to_string();
    assert!(
        message.contains("MPEG-TS") && message.contains("video-converter"),
        "{message}"
    );
    let message = run(
        "video-trim",
        json!({ "input": fixture("tiny-h264.m2ts"), "start": 0.2, "output": dir.path().join("cut2.mp4") }),
    )
    .unwrap_err()
    .to_string();
    assert!(message.contains("video-remux"), "{message}");
}

#[test]
fn remuxing_copies_h264_and_hevc_from_transport_streams_without_re_encoding() {
    let dir = tempfile::tempdir().unwrap();
    for (name, codec, config) in [
        ("tiny-h264.m2ts", *b"avc1", *b"avcC"),
        ("tiny-hevc.ts", *b"hvc1", *b"hvcC"),
    ] {
        let source = fixture(name);
        let target = dir.path().join(format!("{name}.mp4"));
        let output = run("video-remux", json!({ "input": source, "output": target })).unwrap();
        assert_eq!(output.data["re_encoded"], json!(false), "{name}");
        let movie = mp4::read(&target).unwrap();
        let video = movie.tracks.iter().find(|track| track.is_video()).unwrap();
        assert_eq!(video.codec, codec, "{name}");
        let entry = video
            .node
            .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
            .unwrap();
        assert!(
            entry.payload.windows(4).any(|kind| kind == config),
            "{name} has no {}",
            String::from_utf8_lossy(&config)
        );
        assert!(
            pictures(&target) == pictures(&source),
            "{name} pictures changed"
        );
        assert!(sound(&target).2 == sound(&source).2, "{name} sound changed");
    }
    let refused = run(
        "video-remux",
        json!({ "input": fixture("tiny-mpeg2.ts"), "output": dir.path().join("mpeg2.mp4") }),
    )
    .unwrap_err();
    assert!(
        refused.downcast_ref::<Unsupported>().is_some(),
        "{refused:#}"
    );
    assert!(refused.to_string().contains("video-converter"), "{refused}");
    let rewrapped = dir.path().join("matroska.mp4");
    run(
        "video-remux",
        json!({ "input": fixture("tiny-h264-flac.mkv"), "output": rewrapped }),
    )
    .unwrap();
    assert_eq!(
        pictures(&rewrapped),
        pictures(&fixture("tiny-h264-flac.mkv"))
    );
}
