use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::spec::validate;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn tone(path: &Path, rate: u32, seconds: u32) {
    let mut pcm = Vec::new();
    for index in 0..rate * seconds {
        let value = (f64::from(index) * 330.0 * std::f64::consts::TAU / f64::from(rate)).sin();
        let sample = ((value * 9_000.0) as i16).to_le_bytes();
        pcm.extend_from_slice(&sample);
        pcm.extend_from_slice(&sample);
    }
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 4).to_le_bytes());
    file.extend_from_slice(&4u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(&pcm);
    std::fs::write(path, file).unwrap();
}

fn source(dir: &Path) -> PathBuf {
    let video = dir.join("video.mp4");
    super::super::h264_fixture(&video);
    let wav = dir.join("tone.wav");
    tone(&wav, 44_100, 3);
    let joined = dir.join("joined.mp4");
    ok(
        "video-add-audio",
        json!({ "input": video, "audio": wav, "mode": "replace", "output": joined }),
    );
    joined
}

fn still(input: &Path, at: &str, target: &Path) -> image::RgbImage {
    ok(
        "video-frames",
        json!({ "input": input, "at": [at], "format": "png", "output": target }),
    );
    image::open(target).unwrap().to_rgb8()
}

#[test]
fn avi_output_holds_h264_and_mp3_that_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path());
    let avi = dir.path().join("clip.avi");
    let made = ok(
        "video-converter",
        json!({ "input": input, "format": "avi", "quality": "best", "output": avi }),
    )
    .data;
    assert_eq!(made["container"], json!("avi"), "{made}");
    assert_eq!(made["audio"], json!("encoded (MP3)"), "{made}");
    let movie = super::super::demux::open(&avi).unwrap();
    assert_eq!(movie.container, Some("AVI"));
    let report = ok("video-inspector", json!({ "input": avi })).data;
    let source_report = ok("video-inspector", json!({ "input": input })).data;
    assert_eq!(report["width"], source_report["width"], "{report}");
    assert_eq!(report["height"], source_report["height"], "{report}");
    let codecs: Vec<String> = report["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|track| track["codec_name"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert!(
        codecs.iter().any(|codec| codec.contains("H.264")),
        "{report}"
    );
    assert!(codecs.iter().any(|codec| codec.contains("MP3")), "{report}");
    let ours = still(&avi, "1", &dir.path().join("avi.png"));
    let theirs = still(&input, "1", &dir.path().join("mp4.png"));
    assert_eq!(ours.dimensions(), theirs.dimensions());
    let error: f64 = ours
        .as_raw()
        .iter()
        .zip(theirs.as_raw())
        .map(|(a, b)| f64::from(a.abs_diff(*b)).powi(2))
        .sum::<f64>()
        / ours.as_raw().len() as f64;
    let psnr = 10.0 * (255.0f64 * 255.0 / error.max(1e-9)).log10();
    assert!(psnr > 30.0, "{psnr}");
    let sound = dir.path().join("sound.wav");
    ok(
        "extract-audio",
        json!({ "input": avi, "format": "wav", "output": sound }),
    );
    let seconds = ok("audio-inspector", json!({ "input": sound })).data["duration"]
        .as_f64()
        .unwrap();
    let expected = source_report["duration"].as_f64().unwrap();
    assert!((seconds - expected).abs() < 0.15, "{seconds} vs {expected}");
    let silent = dir.path().join("silent.avi");
    let data = ok(
        "video-converter",
        json!({ "input": input, "format": "avi", "audio": "drop", "output": silent }),
    )
    .data;
    assert_eq!(data["audio"], json!("removed"), "{data}");
    let report = ok("video-inspector", json!({ "input": silent })).data;
    assert_eq!(report["tracks"].as_array().unwrap().len(), 1, "{report}");
}

fn picture_samples(path: &Path) -> Vec<Vec<u8>> {
    let movie = super::super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let mut reader = super::super::media_reader::MediaReader::for_track(path, track).unwrap();
    track
        .samples
        .iter()
        .map(|sample| {
            let mut bytes = Vec::new();
            super::super::h264::read_sample(&mut reader, sample, &mut bytes).unwrap();
            bytes
        })
        .collect()
}

#[test]
fn mpeg4_part_2_and_motion_jpeg_are_copied_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "tiny-mpeg4.mp4",
        "tiny-mpeg4.avi",
        "tiny-mpeg4-ipb.avi",
        "tiny-mjpeg.mov",
        "tiny-mjpeg.avi",
    ] {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let output = dir.path().join(format!("{name}.avi"));
        let data = ok(
            "video-converter",
            json!({ "input": input, "format": "avi", "output": output }),
        )
        .data;
        assert_eq!(data["re_encoded"], json!(false), "{name}: {data}");
        assert_eq!(picture_samples(&output), picture_samples(&input), "{name}");
        assert_eq!(
            still(&output, "0.2", &dir.path().join("copy.png")),
            still(&input, "0.2", &dir.path().join("original.png")),
            "{name}"
        );
        let forced = dir.path().join(format!("{name}-h264.avi"));
        let data = ok(
            "video-converter",
            json!({ "input": input, "format": "avi", "codec": "h264", "output": forced }),
        )
        .data;
        assert_eq!(data["re_encoded"], json!(true), "{name}: {data}");
    }
}

fn exp_golomb(bits: &mut impl Iterator<Item = u8>) -> u32 {
    let zeros = bits.by_ref().take_while(|bit| *bit == 0).count();
    let rest = bits
        .by_ref()
        .take(zeros)
        .fold(0u32, |value, bit| value << 1 | u32::from(bit));
    (1 << zeros) - 1 + rest
}

#[test]
fn avi_h264_has_no_reordered_frames() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("video.mp4");
    super::super::h264_fixture(&input);
    let output = dir.path().join("ordered.avi");
    ok(
        "video-converter",
        json!({ "input": input, "format": "avi", "output": output }),
    );
    let samples = picture_samples(&output);
    assert_eq!(samples.len(), 64);
    let mut slices = 0;
    for sample in &samples {
        for start in sample
            .windows(3)
            .enumerate()
            .filter(|(_, code)| *code == [0, 0, 1])
            .map(|(at, _)| at + 3)
        {
            if !matches!(sample[start] & 0x1f, 1 | 5) {
                continue;
            }
            let mut bits = sample[start + 1..]
                .iter()
                .take(12)
                .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1));
            exp_golomb(&mut bits);
            assert_ne!(exp_golomb(&mut bits) % 5, 1, "a B slice was written");
            slices += 1;
        }
    }
    assert!(slices >= 64, "{slices}");
}
