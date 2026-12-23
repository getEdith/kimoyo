use std::fs;
use std::path::Path;
use std::process::Command;

fn kimoyo(threads: &str, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .env("KIMOYO_THREADS", threads)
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

fn picture(path: &Path, seed: u32) {
    let image = image::RgbImage::from_fn(128, 96, |x, y| {
        let wave = |step: u32| (40 + (x * step + y * seed * 3 + (x * y) % 31) % 180) as u8;
        image::Rgb([wave(2 + seed), wave(5), wave(7 * seed)])
    });
    let mut bytes = Vec::new();
    image
        .write_with_encoder(image::codecs::png::PngEncoder::new(&mut bytes))
        .unwrap();
    fs::write(path, bytes).unwrap();
}

struct Clip {
    seconds: &'static str,
    crossfade: &'static str,
}

const FIFTY_SECONDS: Clip = Clip {
    seconds: "20",
    crossfade: "10",
};
const TWELVE_SECONDS: Clip = Clip {
    seconds: "6",
    crossfade: "4",
};

fn slideshow(dir: &Path, clip: &Clip) -> String {
    let pictures: Vec<String> = (1..=4)
        .map(|seed| {
            let path = dir.join(format!("{seed}.png"));
            picture(&path, seed);
            path.to_str().unwrap().to_owned()
        })
        .collect();
    let video = dir.join("source.mp4").to_str().unwrap().to_owned();
    let mut args = vec!["images-to-video"];
    args.extend(pictures.iter().map(String::as_str));
    args.extend([
        "--seconds",
        clip.seconds,
        "--crossfade",
        clip.crossfade,
        "--fps",
        "5",
        "--width",
        "128",
        "--height",
        "96",
        "-o",
        &video,
    ]);
    kimoyo("4", &args);
    video
}

fn without_creation_times(mut bytes: Vec<u8>) -> Vec<u8> {
    for kind in [b"mvhd", b"tkhd", b"mdhd"] {
        let found: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, window)| window == kind)
            .map(|(at, _)| at)
            .collect();
        for at in found {
            bytes[at + 8..at + 16].fill(0);
        }
    }
    bytes
}

fn same_for_any_threads(clip: &Clip, tool: &str, extra: &[&str], ext: &str) {
    let dir = tempfile::tempdir().unwrap();
    let source = slideshow(dir.path(), clip);
    let [one, four] = ["1", "4"].map(|threads| {
        let target = dir.path().join(format!("{threads}.{ext}"));
        let mut args = vec![tool, &source];
        args.extend(extra);
        args.extend(["-o", target.to_str().unwrap()]);
        kimoyo(threads, &args);
        let bytes = fs::read(&target).unwrap();
        assert!(!bytes.is_empty(), "{tool} wrote an empty {ext} file");
        if ext == "mp4" {
            without_creation_times(bytes)
        } else {
            bytes
        }
    });
    assert!(
        one == four,
        "{tool} {extra:?} to {ext} differs between 1 and 4 threads"
    );
}

#[test]
fn converter_writes_the_same_h264_mp4_with_any_thread_count() {
    same_for_any_threads(&FIFTY_SECONDS, "video-converter", &[], "mp4");
}

#[test]
fn converter_writes_the_same_h264_mkv_with_any_thread_count() {
    same_for_any_threads(
        &FIFTY_SECONDS,
        "video-converter",
        &["--codec", "h264"],
        "mkv",
    );
}

#[test]
fn converter_writes_the_same_av1_webm_with_any_thread_count() {
    same_for_any_threads(
        &TWELVE_SECONDS,
        "video-converter",
        &["--speed", "fast"],
        "webm",
    );
}

#[test]
fn compress_writes_the_same_mp4_with_any_thread_count() {
    same_for_any_threads(
        &FIFTY_SECONDS,
        "video-compress",
        &["--bitrate", "150"],
        "mp4",
    );
}

#[test]
fn upright_trim_writes_the_same_mp4_with_any_thread_count() {
    same_for_any_threads(
        &FIFTY_SECONDS,
        "video-trim",
        &["--start", "3", "--end", "47", "--upright"],
        "mp4",
    );
}

#[test]
fn timeline_renders_the_same_mp4_with_any_thread_count() {
    let dir = tempfile::tempdir().unwrap();
    let source = slideshow(dir.path(), &FIFTY_SECONDS);
    let plan = dir.path().join("plan.json");
    let text = serde_json::json!({
        "version": 1,
        "canvas": { "width": 128, "height": 96, "fps": { "num": 5, "den": 1 } },
        "sources": [{ "id": "clip", "path": source, "kind": "video" }],
        "clips": [{ "source": "clip", "start": 0, "end": 200 }],
    });
    fs::write(&plan, text.to_string()).unwrap();
    let [one, four] = ["1", "4"].map(|threads| {
        let target = dir.path().join(format!("{threads}.mp4"));
        kimoyo(
            threads,
            &[
                "timeline-render",
                "--plan-file",
                plan.to_str().unwrap(),
                "-o",
                target.to_str().unwrap(),
            ],
        );
        without_creation_times(fs::read(&target).unwrap())
    });
    assert!(
        one == four,
        "timeline-render differs between 1 and 4 threads"
    );
}
