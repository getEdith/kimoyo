use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const THREADS: &str = "3";
const FRAMES: usize = 60;
const LIMIT: f64 = 6.0;

fn kimoyo(args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .env("KIMOYO_THREADS", THREADS)
        .env("KIMOYO_HW_DECODE", "off")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
}

fn pictures(video: &Path, dir: &Path) -> Vec<Vec<u8>> {
    fs::create_dir(dir).unwrap();
    let folder = format!("{}/", dir.display());
    kimoyo(&[
        "video-frames",
        video.to_str().unwrap(),
        "--every",
        "0.04",
        "--format",
        "png",
        "-o",
        &folder,
    ]);
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|file| image::open(file).unwrap().to_rgb8().into_raw())
        .collect()
}

fn drift(one: &[u8], other: &[u8]) -> f64 {
    assert_eq!(one.len(), other.len());
    let total: f64 = one
        .iter()
        .zip(other)
        .map(|(one, other)| f64::from(one.abs_diff(*other)))
        .sum();
    total / one.len() as f64
}

#[test]
fn mkv_and_mp4_show_the_same_h264_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/moving-h264.mp4");
    let [mp4, mkv] = ["mp4", "mkv"].map(|ext| {
        let output = dir.path().join(format!("made.{ext}"));
        kimoyo(&[
            "video-converter",
            source.to_str().unwrap(),
            "--codec",
            "h264",
            "-o",
            output.to_str().unwrap(),
        ]);
        let made = pictures(&output, &dir.path().join(ext));
        assert_eq!(made.len(), FRAMES, "{ext}");
        made
    });
    let next_frame = drift(&mp4[0], &mp4[1]);
    assert!(
        next_frame > 2.0 * LIMIT,
        "the video barely moves: {next_frame}"
    );
    let wrong: Vec<(usize, f64)> = mkv
        .iter()
        .zip(&mp4)
        .map(|(mkv, mp4)| drift(mkv, mp4))
        .enumerate()
        .filter(|(_, drift)| *drift > LIMIT)
        .collect();
    assert!(wrong.is_empty(), "the MKV shows wrong pictures: {wrong:?}");
}
