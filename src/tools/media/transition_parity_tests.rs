use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbImage};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::spec::validate;

const SUMS: &str = "SHA256SUMS";
const PIXELS: &str = "PIXELS.sha256";
const FROZEN: &str = "KIMOYO_TRANSITION_GOLDENS";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/transitions")
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            text.push_str(&format!("{byte:02x}"));
            text
        })
}

fn files_under(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, root, out);
        } else {
            let relative = path.strip_prefix(root).unwrap();
            out.insert(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn check_sums(root: &Path) {
    let listed: BTreeMap<String, String> = std::fs::read_to_string(root.join(SUMS))
        .unwrap()
        .lines()
        .map(|line| {
            let (sum, name) = line.split_once("  ").unwrap();
            (name.to_owned(), sum.to_owned())
        })
        .collect();
    let mut present = BTreeSet::new();
    files_under(root, root, &mut present);
    present.remove(SUMS);
    let expected: BTreeSet<String> = listed.keys().cloned().collect();
    let missing: Vec<_> = expected.difference(&present).collect();
    let extra: Vec<_> = present.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "fixture files differ from {SUMS}: missing {missing:?}, extra {extra:?}"
    );
    for (name, sum) in &listed {
        let bytes = std::fs::read(root.join(name)).unwrap();
        assert_eq!(&hex(&bytes), sum, "{name} does not match {SUMS}");
    }
}

fn layout(image: &DynamicImage) -> &'static str {
    match image {
        DynamicImage::ImageLuma8(_) => "l8",
        DynamicImage::ImageLumaA8(_) => "la8",
        DynamicImage::ImageRgb8(_) => "rgb8",
        DynamicImage::ImageRgba8(_) => "rgba8",
        DynamicImage::ImageLuma16(_) => "l16",
        DynamicImage::ImageLumaA16(_) => "la16",
        DynamicImage::ImageRgb16(_) => "rgb16",
        DynamicImage::ImageRgba16(_) => "rgba16",
        DynamicImage::ImageRgb32F(_) => "rgb32f",
        DynamicImage::ImageRgba32F(_) => "rgba32f",
        _ => "other",
    }
}

fn pixel_line(image: &DynamicImage) -> String {
    format!(
        "{} {}x{} {}",
        layout(image),
        image.width(),
        image.height(),
        hex(image.as_bytes())
    )
}

fn expected_pixels(fixture: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(fixture.join(PIXELS))
        .unwrap()
        .lines()
        .map(|line| {
            let (head, name) = line.split_once("  ").unwrap();
            assert_eq!(head.split(' ').count(), 3, "bad {PIXELS} line {line:?}");
            (name.to_owned(), head.to_owned())
        })
        .collect()
}

fn frame_number(name: &str) -> Option<u64> {
    name.strip_prefix("frame-")?
        .strip_suffix(".png")?
        .parse()
        .ok()
}

fn frozen_frames(root: &Path) -> Vec<String> {
    let mut found = BTreeSet::new();
    files_under(root, root, &mut found);
    found
        .into_iter()
        .filter(|name| {
            name.split_once('/')
                .is_some_and(|(_, file)| !file.contains('/') && frame_number(file).is_some())
        })
        .collect()
}

fn checked_pictures(
    root: &Path,
    names: &[String],
    expected: &BTreeMap<String, String>,
) -> BTreeMap<String, DynamicImage> {
    let mut out = BTreeMap::new();
    for name in names {
        let image = image::open(root.join(name)).unwrap();
        if let Some(want) = expected.get(name) {
            assert_eq!(
                &pixel_line(&image),
                want,
                "decoded pixels of {name} differ from {PIXELS}"
            );
        }
        out.insert(name.clone(), image);
    }
    out
}

fn plan(root: &Path, name: &str) -> Value {
    let transition =
        |kind: &str, duration: f64| json!([{ "at": 30, "kind": kind, "duration": duration }]);
    let transitions = match name {
        "fade" | "flash" | "blur" | "zoom" => transition(name, 0.6),
        "fade-clamped" => transition("fade", 1.0),
        other => panic!("no plan for the golden case {other}"),
    };
    json!({
        "version": 2,
        "canvas": { "width": 640, "height": 360, "fps": { "num": 30, "den": 1 }, "frames": 60 },
        "sources": [{ "id": "screen", "path": root.join("screen.mov"), "kind": "video" }],
        "clips": [
            { "source": "screen", "start": 0, "end": 30, "in": 0 },
            { "source": "screen", "start": 30, "end": 60, "in": 1 }
        ],
        "transitions": transitions
    })
}

fn render(plan: &Value, frames: &[u64], folder: &Path) {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let args = json!({
        "plan": plan.to_string(),
        "mode": "frames",
        "frames": frames.iter().map(u64::to_string).collect::<Vec<_>>(),
        "output": folder,
    });
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap()).unwrap();
}

#[derive(Default)]
struct Stats {
    worst: u8,
    above_one: usize,
    above_two: usize,
}

fn compare(ours: &RgbImage, golden: &RgbImage) -> Stats {
    let mut stats = Stats::default();
    for (x, y, want) in golden.enumerate_pixels() {
        let got = ours.get_pixel(x, y);
        let delta = (0..3)
            .map(|channel| got.0[channel].abs_diff(want.0[channel]))
            .max()
            .unwrap_or(0);
        stats.worst = stats.worst.max(delta);
        stats.above_one += usize::from(delta > 1);
        stats.above_two += usize::from(delta > 2);
    }
    stats
}

#[test]
fn timeline_render_draws_transitions_like_studio_goldens() {
    let fixture = fixture();
    let frozen = std::env::var_os(FROZEN).map(PathBuf::from);
    if frozen.is_none() && !fixture.is_dir() {
        println!(
            "skipped: {} is not here, as in a published crate",
            fixture.display()
        );
        return;
    }
    check_sums(&fixture);
    let expected = expected_pixels(&fixture);
    let root = frozen.clone().unwrap_or_else(|| fixture.clone());
    let names: Vec<String> = match &frozen {
        Some(root) => frozen_frames(root),
        None => expected.keys().cloned().collect(),
    };
    assert_eq!(
        std::fs::read(root.join("screen.mov")).unwrap(),
        std::fs::read(fixture.join("screen.mov")).unwrap(),
        "screen.mov differs from the committed fixture"
    );
    let pictures = checked_pictures(&root, &names, &expected);
    println!(
        "goldens: {} ({} frames)",
        if frozen.is_some() {
            "frozen folder"
        } else {
            "committed fixture"
        },
        names.len()
    );
    let mut cases: BTreeMap<&str, Vec<(u64, RgbImage)>> = BTreeMap::new();
    for (name, image) in &pictures {
        let Some((case, file)) = name.split_once('/') else {
            continue;
        };
        if let Some(frame) = frame_number(file) {
            cases
                .entry(case)
                .or_default()
                .push((frame, image.to_rgb8()));
        }
    }
    assert!(!cases.is_empty(), "no golden frames in {PIXELS}");
    let rendered = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    println!("case          frame  max  >1  >2");
    for (name, frames) in &cases {
        let folder = rendered.path().join(name);
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        render(&plan(&root, name), &numbers, &folder);
        for (frame, golden) in frames {
            let ours = image::open(folder.join(format!("frame-{frame:06}.png")))
                .unwrap()
                .to_rgb8();
            assert_eq!(golden.dimensions(), ours.dimensions());
            let stats = compare(&ours, golden);
            println!(
                "{name:<13} {frame:>5} {:>4} {:>3} {:>3}",
                stats.worst, stats.above_one, stats.above_two
            );
            if stats.worst > 2 {
                failures.push(format!("{name} frame {frame} max {}", stats.worst));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
