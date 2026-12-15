use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn json(args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.push("--json");
    let (code, out, err) = run(&all);
    assert_eq!(code, 0, "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn inspect(path: &Path) -> Value {
    json(&["video-inspector", text(path)])
}

fn round_trip_frames(dir: &Path, path: &Path) -> u64 {
    let back = dir.join(format!(
        "{}-back.mp4",
        path.file_stem().unwrap().to_string_lossy()
    ));
    let made = json(&[
        "video-converter",
        text(path),
        "--speed",
        "fast",
        "--audio",
        "drop",
        "--output",
        text(&back),
    ]);
    made["frames"].as_u64().unwrap()
}

fn ffprobe(path: &Path) -> Option<String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-show_entries",
            "stream=codec_name,nb_read_frames",
            "-of",
            "compact=p=0:nk=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    assert!(
        output.status.success(),
        "ffprobe rejected {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[test]
fn converts_h264_aac_to_av1_opus_webm() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("clip.webm");
    let made = json(&[
        "video-converter",
        text(&fixture("tiny-h264-aac.mp4")),
        "--speed",
        "fast",
        "--output",
        text(&out),
    ]);
    let data = &made;
    assert_eq!(data["video_codec"], "AV1 Main", "{made}");
    assert_eq!(data["container"], "webm");
    assert_eq!(data["audio"], "encoded (Opus)");
    assert_eq!(data["frames"], 30);
    let info = inspect(&out);
    assert_eq!(info["container"], "WebM", "{info}");
    assert_eq!(info["video_codec"], "AV1");
    assert_eq!(info["audio_codec"], "Opus");
    assert_eq!(info["width"], 160);
    assert_eq!(info["height"], 96);
    let duration = info["duration"].as_f64().unwrap();
    assert!((1.9..2.2).contains(&duration), "{duration}");
    assert_eq!(round_trip_frames(dir.path(), &out), 30);
    if let Some(probe) = ffprobe(&out) {
        assert!(probe.contains("av1|30"), "{probe}");
        assert!(probe.contains("opus|"), "{probe}");
    }
}

#[test]
fn converts_to_mkv_copying_aac_and_with_av1() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("clip.mkv");
    let made = json(&[
        "video-to-mkv",
        text(&fixture("tiny-h264-aac.mp4")),
        "--output",
        text(&out),
    ]);
    let data = &made;
    assert_eq!(data["video_codec"], "H.264 High", "{made}");
    assert_eq!(data["audio"], "copied");
    let info = inspect(&out);
    assert_eq!(info["container"], "Matroska (MKV)", "{info}");
    assert_eq!(info["video_codec"], "H.264 / AVC");
    assert_eq!(info["audio_codec"], "AAC");
    assert_eq!(round_trip_frames(dir.path(), &out), 30);
    if let Some(probe) = ffprobe(&out) {
        assert!(probe.contains("h264|30"), "{probe}");
        assert!(probe.contains("aac|88"), "{probe}");
    }
    let av1 = dir.path().join("av1.mkv");
    let made = json(&[
        "video-converter",
        text(&fixture("tiny-h264-flac.mkv")),
        "--codec",
        "av1",
        "--speed",
        "fast",
        "--output",
        text(&av1),
    ]);
    assert_eq!(made["video_codec"], "AV1 Main", "{made}");
    assert_eq!(made["audio"], "encoded (AAC)");
    let info = inspect(&av1);
    assert_eq!(info["video_codec"], "AV1", "{info}");
    assert_eq!(info["audio_codec"], "AAC");
    assert_eq!(round_trip_frames(dir.path(), &av1), 20);
    if let Some(probe) = ffprobe(&av1) {
        assert!(probe.contains("av1|20"), "{probe}");
    }
}

#[test]
fn copies_opus_from_webm_into_webm() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("again.webm");
    let made = json(&[
        "video-to-webm",
        text(&fixture("tiny-vp9.webm")),
        "--speed",
        "fast",
        "--quality",
        "low",
        "--output",
        text(&out),
    ]);
    assert_eq!(made["audio"], "copied", "{made}");
    let info = inspect(&out);
    assert_eq!(info["audio_codec"], "Opus", "{info}");
    assert_eq!(round_trip_frames(dir.path(), &out), 20);
}

#[test]
fn rejects_codecs_a_container_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("tiny-h264-aac.mp4");
    for (codec, name) in [("av1", "x.mp4"), ("h264", "x.webm")] {
        let target = dir.path().join(name);
        let (code, _, err) = run(&[
            "video-converter",
            text(&input),
            "--codec",
            codec,
            "--output",
            text(&target),
        ]);
        assert_eq!(code, 2, "{codec} {name}: {err}");
        assert!(!target.exists());
    }
}
