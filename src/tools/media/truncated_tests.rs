use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{demux, mp4};
use crate::output::Output;
use crate::spec::{ErrorKind, Unsupported, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map)?)
}

fn fixture(dir: &Path, name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let packed = root.join(format!("{name}.gz"));
    let bytes = if packed.exists() {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(packed).unwrap())
            .read_to_end(&mut out)
            .unwrap();
        out
    } else {
        fs::read(root.join(name)).unwrap()
    };
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn cut(source: &Path, length: u64, label: &str) -> PathBuf {
    let bytes = fs::read(source).unwrap();
    let path = source.with_file_name(format!(
        "{label}-{}",
        source.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&path, &bytes[..usize::try_from(length).unwrap()]).unwrap();
    path
}

fn media_end(path: &Path) -> u64 {
    mp4::read(path)
        .unwrap()
        .tracks
        .iter()
        .flat_map(|track| &track.samples)
        .map(|sample| sample.offset + u64::from(sample.size))
        .max()
        .unwrap()
}

fn last_sample_cut(path: &Path) -> u64 {
    let movie = mp4::read(path).unwrap();
    let last = movie
        .tracks
        .iter()
        .flat_map(|track| &track.samples)
        .max_by_key(|sample| sample.offset + u64::from(sample.size))
        .copied()
        .unwrap();
    last.offset + u64::from(last.size) / 2
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn refusal(name: &str, args: Value) -> String {
    let error = run(name, args.clone()).expect_err(&format!("{name} accepted {args}"));
    assert!(
        error.downcast_ref::<Unsupported>().is_some(),
        "{name}: not Unsupported: {error:#}"
    );
    error.to_string()
}

fn rewrites(input: &Path, out: &Path) -> Vec<(&'static str, Value)> {
    let target = |tag: &str| text(&out.join(format!("{tag}.mp4")));
    vec![
        (
            "video-rotate",
            json!({"input": text(input), "rotate": "90", "output": target("rotated")}),
        ),
        (
            "video-trim",
            json!({"input": text(input), "start": 0.2, "output": target("trimmed")}),
        ),
        (
            "video-remux",
            json!({"input": text(input), "output": target("remuxed")}),
        ),
        (
            "mute-video",
            json!({"input": text(input), "output": target("muted")}),
        ),
        (
            "video-speed",
            json!({"input": text(input), "speed": 2.0, "audio": "drop", "output": target("faster")}),
        ),
        (
            "video-concat",
            json!({"input": [text(input), text(input)], "output": target("joined")}),
        ),
        (
            "extract-audio",
            json!({"input": text(input), "format": "m4a", "output": text(&out.join("audio.m4a"))}),
        ),
    ]
}

fn assert_refused(input: &Path, out: &Path) {
    fs::create_dir_all(out).unwrap();
    let size = fs::metadata(input).unwrap().len();
    for (name, args) in rewrites(input, out) {
        let message = refusal(name, args);
        assert!(message.contains("is truncated"), "{name}: {message}");
        assert!(message.contains("sample "), "{name}: {message}");
        assert!(message.contains("of track "), "{name}: {message}");
        assert!(
            message.contains(&format!("the file is {size} bytes long")),
            "{name}: {message}"
        );
        assert!(message.contains("video-repair"), "{name}: {message}");
    }
    assert_eq!(
        fs::read_dir(out).unwrap().count(),
        0,
        "a refused rewrite left a file behind"
    );
}

#[test]
fn lossless_rewrites_refuse_an_mp4_whose_samples_run_past_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let front = fixture(dir.path(), "tiny-repair-front.mp4");
    let frag = fixture(dir.path(), "tiny-repair-frag.mp4");
    let size = fs::metadata(&front).unwrap().len();
    let cases = [
        cut(&front, size * 7 / 10, "mdat"),
        cut(&front, last_sample_cut(&front), "last"),
        cut(&frag, last_sample_cut(&frag), "last"),
    ];
    for (index, damaged) in cases.iter().enumerate() {
        assert_refused(damaged, &dir.path().join(format!("out-{index}")));
        let opened = demux::open(damaged).unwrap_err();
        assert!(mp4::is_truncation(&opened), "{opened:#}");
        let inspected = refusal("video-inspector", json!({"input": text(damaged)}));
        assert!(inspected.contains("is truncated"), "{inspected}");
        let reencoded = run(
            "video-compress",
            json!({"input": text(damaged), "output": text(&dir.path().join(format!("small-{index}.mp4")))}),
        )
        .unwrap_err();
        assert!(ErrorKind::of(&reencoded).is_clean(), "{reencoded:#}");
        let repaired = dir.path().join(format!("repaired-{index}.mp4"));
        let output = run(
            "video-repair",
            json!({"input": text(damaged), "output": text(&repaired)}),
        )
        .unwrap();
        assert_eq!(
            output.data["method"],
            "trimmed the index to the complete frames"
        );
        assert!(output.data["dropped_samples"].as_u64().unwrap() > 0);
        let movie = demux::open(&repaired).unwrap();
        assert!(movie.tracks.iter().any(mp4::Track::is_video));
    }
}

#[test]
fn intact_mp4s_still_rewrite_losslessly() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-repair-front.mp4", "tiny-repair-frag.mp4"] {
        let input = fixture(dir.path(), name);
        assert!(media_end(&input) <= fs::metadata(&input).unwrap().len());
        let out = dir.path().join(format!("out-{name}"));
        fs::create_dir_all(&out).unwrap();
        for (tool, args) in rewrites(&input, &out) {
            let output =
                run(tool, args.clone()).unwrap_or_else(|error| panic!("{tool}: {error:#}"));
            for file in &output.files {
                demux::open(file).unwrap_or_else(|error| panic!("{tool}: {error:#}"));
            }
        }
    }
}

#[test]
fn other_containers_never_copy_past_the_end() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "tiny-h264-ref.mkv",
        "tiny-mpeg4.avi",
        "tiny-h264.m2ts",
        "tiny-mpeg4.mov",
    ] {
        let input = fixture(dir.path(), name);
        let size = fs::metadata(&input).unwrap().len();
        for (step, length) in [size * 6 / 10, size - 7].into_iter().enumerate() {
            let damaged = cut(&input, length, &format!("cut{step}"));
            if let Ok(movie) = demux::open(&damaged) {
                for track in movie
                    .tracks
                    .iter()
                    .filter(|track| track.scattered.is_none())
                {
                    assert!(
                        track
                            .samples
                            .iter()
                            .all(|sample| sample.offset + u64::from(sample.size) <= length),
                        "{name}: demux::open kept a sample past the end"
                    );
                }
            }
            for tool in ["video-remux", "video-rotate"] {
                let target = dir.path().join(format!("{tool}-{step}-{name}.mp4"));
                let mut args = json!({"input": text(&damaged), "output": text(&target)});
                if tool == "video-rotate" {
                    args["rotate"] = json!("90");
                }
                match run(tool, args) {
                    Ok(_) => {
                        let movie = demux::open(&target)
                            .unwrap_or_else(|error| panic!("{tool} {name}: {error:#}"));
                        assert!(!movie.tracks.is_empty(), "{tool} {name}");
                    }
                    Err(error) => {
                        assert!(ErrorKind::of(&error).is_clean(), "{tool} {name}: {error:#}");
                        assert!(!target.exists(), "{tool} {name} left a partial file");
                    }
                }
            }
        }
    }
}
