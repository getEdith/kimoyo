use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::h264::Clip;
use super::mp4;
use crate::output::Output;
use crate::spec::{Unsupported, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn unsupported(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert!(
        error.downcast_ref::<Unsupported>().is_some(),
        "not Unsupported: {error:#}"
    );
    error.to_string()
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn all_frames(input: &Path, folder: &Path) -> Vec<image::GrayImage> {
    let output = ok(
        "video-frames",
        json!({ "input": text(input), "every_frame": 1, "format": "png", "output": format!("{}/", folder.display()) }),
    );
    output
        .files
        .iter()
        .map(|path| image::open(path).unwrap().to_luma8())
        .collect()
}

fn difference(a: &image::GrayImage, b: &image::GrayImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let total: u64 = a
        .as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.as_raw().len() as f64
}

#[test]
fn every_container_and_codec_decodes_frames_in_display_order() {
    let dir = tempfile::tempdir().unwrap();
    let reference = all_frames(&fixture("tiny-h264.mp4"), &dir.path().join("reference"));
    assert_eq!(reference.len(), 20);
    let moving = difference(&reference[4], &reference[5]);
    assert!(moving > 3.0, "the test pattern should move: {moving}");
    for (name, profile) in [
        ("tiny-hevc.mp4", "HEVC Main"),
        ("tiny-hevc-422.mov", "HEVC Range Extensions"),
        ("tiny-av1.mp4", "AV1 Main"),
        ("tiny-h264-flac.mkv", "H.264 High"),
        ("tiny-fragmented.mp4", "H.264 High"),
        ("tiny-vp9.webm", "VP9 Profile 0"),
        ("tiny-prores.mov", "ProRes 422 Proxy"),
    ] {
        let clip = Clip::open(&fixture(name)).unwrap();
        assert_eq!(clip.profile(), profile, "{name}");
        assert_eq!((clip.width, clip.height), (160, 96), "{name}");
        assert_eq!(clip.order.len(), 20, "{name}");
        let frames = all_frames(&fixture(name), &dir.path().join(name));
        assert_eq!(frames.len(), 20, "{name}");
        for (index, frame) in frames.iter().enumerate() {
            let own = difference(frame, &reference[index]);
            for other in [index.wrapping_sub(1), index + 1] {
                if let Some(neighbour) = reference.get(other) {
                    let error = difference(frame, neighbour);
                    assert!(
                        own < error,
                        "{name} frame {index} matches reference frame {other} ({error}) better than its own ({own})"
                    );
                }
            }
            assert!(own < moving, "{name} frame {index} is off by {own}");
        }
    }
}

#[test]
fn sparse_hevc_frames_start_from_a_usable_keyframe() {
    let dir = tempfile::tempdir().unwrap();
    let reference = all_frames(&fixture("tiny-h264.mp4"), &dir.path().join("reference"));
    let output = ok(
        "video-frames",
        json!({ "input": text(&fixture("tiny-hevc.mp4")), "at": ["0.7", "1.5"], "format": "png", "output": format!("{}/", dir.path().join("sparse").display()) }),
    );
    assert_eq!(output.files.len(), 2);
    for (path, index) in output.files.iter().zip([7, 15]) {
        let frame = image::open(path).unwrap().to_luma8();
        assert!(difference(&frame, &reference[index]) < 3.0, "frame {index}");
    }
}

#[test]
fn inspector_reads_matroska_webm_avi_and_fragmented_mp4() {
    for (name, container, video, audio) in [
        (
            "tiny-h264-flac.mkv",
            "Matroska (MKV)",
            "H.264 / AVC",
            "FLAC",
        ),
        ("tiny-vp9.webm", "WebM", "VP9", "Opus"),
        ("tiny-mpeg4.avi", "AVI", "MPEG-4 Part 2", "MP3"),
        (
            "tiny-fragmented.mp4",
            "MPEG-4 (iso5), fragmented",
            "H.264 / AVC",
            "AAC",
        ),
    ] {
        let output = ok("video-inspector", json!({ "input": text(&fixture(name)) }));
        let data = &output.data;
        assert_eq!(data["container"], container, "{name}");
        assert_eq!(data["video_codec"], video, "{name}");
        assert_eq!(data["audio_codec"], audio, "{name}");
        assert_eq!(data["width"], 160, "{name}");
        assert_eq!(data["height"], 96, "{name}");
        let duration = data["duration"].as_f64().unwrap();
        assert!((1.9..2.4).contains(&duration), "{name}: {duration}");
        let frames = data["tracks"][0]["frames"].as_u64().unwrap();
        assert!((19..=21).contains(&frames), "{name}: {frames}");
        assert!(!output.text.contains("does not include"), "{}", output.text);
    }
}

#[test]
fn matroska_is_rewrapped_into_mp4_when_its_codecs_fit() {
    let dir = tempfile::tempdir().unwrap();
    let cut = dir.path().join("cut.mp4");
    ok(
        "video-trim",
        json!({ "input": text(&fixture("tiny-h264-flac.mkv")), "start": 0.5, "end": 1.5, "output": text(&cut) }),
    );
    let movie = mp4::read(&cut).unwrap();
    assert_eq!(movie.tracks.len(), 2);
    assert_eq!(&movie.tracks[1].codec, b"fLaC");
    let clip = Clip::open(&cut).unwrap();
    assert!((clip.duration() - 1.0).abs() < 0.11, "{}", clip.duration());
    let fragments = dir.path().join("frag.mp4");
    ok(
        "mute-video",
        json!({ "input": text(&fixture("tiny-fragmented.mp4")), "output": text(&fragments) }),
    );
    let muted = mp4::read(&fragments).unwrap();
    assert!(!muted.fragmented);
    assert_eq!(muted.tracks.len(), 1);
    assert_eq!(muted.tracks[0].samples.len(), 20);
    let vp9 = dir.path().join("x.mp4");
    ok(
        "video-trim",
        json!({ "input": text(&fixture("tiny-vp9.webm")), "start": 0.5, "output": text(&vp9) }),
    );
    let moved = mp4::read(&vp9).unwrap();
    assert_eq!(&moved.tracks[0].codec, b"vp09");
    assert_eq!(&moved.tracks[1].codec, b"Opus");
    let refused = unsupported(
        "video-trim",
        json!({ "input": text(&fixture("tiny-vp8.webm")), "start": 0.5, "output": text(&dir.path().join("y.mp4")) }),
    );
    assert!(refused.contains("V_VP8"), "{refused}");
    assert!(
        refused.contains("re-encode it with video-converter"),
        "{refused}"
    );
}

#[test]
fn reencoding_reads_hevc_and_matroska_input() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-hevc.mp4", "tiny-h264-flac.mkv"] {
        let target = dir.path().join(format!("{name}.mp4"));
        let output = ok(
            "video-resize",
            json!({ "input": text(&fixture(name)), "width": 80, "output": text(&target) }),
        );
        assert_eq!(output.data["frames"], 20, "{name}");
        let clip = Clip::open(&target).unwrap();
        assert_eq!((clip.width, clip.height), (80, 48));
    }
}

#[test]
fn undecodable_and_truncated_videos_fail_as_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let message = unsupported(
        "video-thumbnails",
        json!({ "input": text(&fixture("tiny-msmpeg4.avi")) }),
    );
    assert!(message.contains("MP43"), "{message}");
    let bytes = fs::read(fixture("tiny-h264.mp4")).unwrap();
    let moov = bytes
        .windows(4)
        .position(|window| window == b"moov")
        .unwrap();
    let cut = dir.path().join("cut.mp4");
    let end = if moov > bytes.len() / 2 {
        moov - 4
    } else {
        bytes.len() * 3 / 4
    };
    fs::write(&cut, &bytes[..end]).unwrap();
    let message = unsupported("video-inspector", json!({ "input": text(&cut) }));
    assert!(message.contains("moov"), "{message}");
    let short = dir.path().join("short.mkv");
    let mkv = fs::read(fixture("tiny-h264-flac.mkv")).unwrap();
    fs::write(&short, &mkv[..200]).unwrap();
    unsupported("video-inspector", json!({ "input": text(&short) }));
}

#[test]
fn exact_trims_report_the_hidden_frames_they_store() {
    let dir = tempfile::tempdir().unwrap();
    let exact = ok(
        "video-trim",
        json!({ "input": text(&fixture("tiny-h264.mp4")), "start": 1.3, "end": 1.8, "output": text(&dir.path().join("exact.mp4")) }),
    );
    assert_eq!(exact.data["keyframe"], 0.8);
    assert_eq!(exact.data["hidden_frames"], 5);
    let warning = exact.data["warnings"][0].as_str().unwrap();
    assert!(warning.contains("5 hidden frames"), "{warning}");
    let keyframe = ok(
        "video-trim",
        json!({ "input": text(&fixture("tiny-h264.mp4")), "start": 1.3, "end": 1.8, "start_mode": "keyframe", "output": text(&dir.path().join("keyframe.mp4")) }),
    );
    assert_eq!(keyframe.data["hidden_frames"], 0);
    assert!(keyframe.data.get("warnings").is_none());
}

#[test]
fn hevc_leading_pictures_decode_with_any_worker_count() {
    let clip = Clip::open(&fixture("tiny-hevc.mp4")).unwrap();
    let all: Vec<usize> = (0..clip.video().samples.len()).collect();
    let jobs = clip.sparse_jobs(&all).unwrap();
    for cap in 1..=4 {
        let mut split = Vec::new();
        for job in &jobs {
            split.extend(clip.range_jobs(&job.emit, cap, false).unwrap());
        }
        let decoded = clip
            .run(&split, 1, &|_, frames: &mut super::h264::Frames<'_>| {
                let mut seen = 0;
                while frames.next()?.is_some() {
                    seen += 1;
                }
                Ok(seen)
            })
            .unwrap();
        assert_eq!(decoded.iter().sum::<usize>(), all.len(), "cap {cap}");
    }
}

fn sine_snr(path: &Path) -> (usize, f64) {
    let mut reader = hound::WavReader::open(path).unwrap();
    assert_eq!(reader.spec().channels, 1);
    let rate = f64::from(reader.spec().sample_rate);
    let samples: Vec<f64> = reader
        .samples::<i16>()
        .map(|sample| f64::from(sample.unwrap()) / 32_768.0)
        .collect();
    let (mut signal, mut noise) = (0.0, 0.0);
    for (index, sample) in samples.iter().take(12_000).enumerate() {
        let expected = 0.125 * (std::f64::consts::TAU * 440.0 * index as f64 / rate).sin();
        signal += expected * expected;
        noise += (sample - expected) * (sample - expected);
    }
    (samples.len(), 10.0 * (signal / noise.max(1e-12)).log10())
}

#[test]
fn apple_audio_decodes_to_its_exact_length() {
    let dir = tempfile::tempdir().unwrap();
    for (name, codec, frames, floor) in [
        ("tiny-opus.caf", "Opus", 12_000, 10.0),
        ("tiny-aac.m4a", "AAC", 12_000, 20.0),
        ("tiny-ima4.caf", "Apple IMA4 ADPCM", 12_000, 40.0),
        ("tiny-ima4.aifc", "Apple IMA4 ADPCM", 12_032, 40.0),
    ] {
        let info = ok("audio-info", json!({ "input": text(&fixture(name)) }));
        assert_eq!(info.data["codec"], codec, "{name}");
        let target = dir.path().join(format!("{name}.wav"));
        ok(
            "audio-converter",
            json!({ "input": text(&fixture(name)), "format": "wav", "output": text(&target) }),
        );
        let (decoded, snr) = sine_snr(&target);
        assert_eq!(decoded, frames, "{name}");
        assert!(snr > floor, "{name} is {snr:.1} dB from the source tone");
    }
}

#[test]
fn alac_output_is_lossless() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("noise.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&source, spec).unwrap();
    let mut state = 12_345u32;
    let mut original = Vec::new();
    for _ in 0..10_000 * 2 {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let sample = ((state >> 16) as i16) / 4;
        original.push(sample);
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    let alac = dir.path().join("noise.m4a");
    let written = ok(
        "audio-to-alac",
        json!({ "input": text(&source), "output": text(&alac) }),
    );
    assert_eq!(written.data["format"], "ALAC 16-bit");
    let info = ok("audio-info", json!({ "input": text(&alac) }));
    assert_eq!(info.data["codec"], "ALAC");
    let back = dir.path().join("back.wav");
    ok(
        "audio-converter",
        json!({ "input": text(&alac), "format": "wav", "output": text(&back) }),
    );
    let decoded: Vec<i16> = hound::WavReader::open(&back)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect();
    assert_eq!(decoded, original);
}

#[test]
fn mov_writers_give_aac_a_quicktime_sound_description() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture("tiny-h264-aac.mp4");
    for tool in ["video-remux", "video-converter"] {
        let target = dir.path().join(format!("{tool}.mov"));
        ok(
            tool,
            json!({ "input": text(&source), "output": text(&target) }),
        );
        let movie = mp4::read(&target).unwrap();
        assert_eq!(movie.brand.trim(), "qt", "{tool}");
        let sound = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
        let stsd = sound
            .node
            .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
            .unwrap();
        let entry = &stsd.payload[8..];
        assert_eq!(&entry[4..8], b"mp4a", "{tool}");
        assert_eq!(
            &entry[16..18],
            &[0, 1],
            "{tool}: sound description version 1"
        );
        assert_eq!(&entry[28..30], &[0xff, 0xfe], "{tool}: compression id -2");
        let wave = entry
            .windows(4)
            .position(|window| window == b"wave")
            .unwrap();
        assert_eq!(&entry[wave + 8..wave + 12], b"frma", "{tool}");
        assert!(
            entry[wave..].windows(4).any(|window| window == b"esds"),
            "{tool}"
        );
        assert!(
            mp4::quicktime_aac(entry).is_none(),
            "{tool}: converted once"
        );
        let config = mp4::sound_entry(sound).and_then(|entry| entry.decoder_config());
        assert!(config.is_some(), "{tool}: the AAC config is still found");
        let back = dir.path().join(format!("{tool}-back.mp4"));
        ok(
            "video-remux",
            json!({ "input": text(&target), "output": text(&back) }),
        );
        let again = mp4::read(&back).unwrap();
        assert_eq!(again.tracks.len(), 2, "{tool}");
    }
}
