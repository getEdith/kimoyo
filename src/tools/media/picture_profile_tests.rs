use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Value, json};

use super::parity_support::{goldens, render};

const FROZEN: &str = "KIMOYO_PICTURE_GOLDENS";
const SHARED: [&str; 5] = [
    "patches-adobe.jpg",
    "patches-p3.png",
    "patches-srgb.png",
    "patches-untagged.png",
    "screen.mov",
];
const COLUMNS: usize = 8;
const ROWS: usize = 4;
const BEHIND_THE_SCREEN: [usize; 8] = [10, 11, 12, 13, 18, 19, 20, 21];

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/picture-profiles")
}

fn parts(name: &str) -> (&str, &str, &str) {
    let mut parts = name.split('-');
    (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    )
}

fn plan(name: &str, root: &Path, (width, height): (usize, usize)) -> Value {
    let (layer, picture, canvas) = parts(name);
    let file = if picture == "adobe" {
        "patches-adobe.jpg".to_owned()
    } else {
        format!("patches-{picture}.png")
    };
    let shown = if layer == "clip" { "picture" } else { "screen" };
    let mut plan = json!({
        "version": 2,
        "canvas": {
            "width": width, "height": height, "fps": {"num": 30, "den": 1},
            "frames": 30, "background": "#171b25",
            "color": if canvas == "rec709" { "rec709" } else { "display-p3" }
        },
        "sources": [
            {"id": "screen", "path": root.join("screen.mov"), "kind": "video"},
            {"id": "picture", "path": root.join(file), "kind": "image"}
        ],
        "clips": [{"source": shown, "start": 0, "end": 30, "mute": true}],
    });
    match layer {
        "overlay" => {
            plan["annotations"] = json!([{
                "start": 0, "end": 30, "position": {"x": 50, "y": 50},
                "size": {"width": 50, "height": 50}, "image": {"source": "picture"}
            }]);
        }
        "wallpaper" => plan["backdrop"] = json!({"padding": 25, "wallpaper": "picture"}),
        _ => {}
    }
    plan
}

fn centre(layer: &str, index: usize, (width, height): (usize, usize)) -> (u32, u32) {
    let (column, row) = (index % COLUMNS, index / COLUMNS);
    let (left, top, wide, high) = if layer == "overlay" {
        (width / 4, height / 4, width / 2, height / 2)
    } else {
        (0, 0, width, height)
    };
    (
        (left + (2 * column + 1) * wide / (2 * COLUMNS)) as u32,
        (top + (2 * row + 1) * high / (2 * ROWS)) as u32,
    )
}

fn limit(name: &str, golden: u8) -> u8 {
    if name.ends_with("p3-rec709") && (1..=2).contains(&golden) {
        4
    } else {
        2
    }
}

fn compare(name: &str, size: (usize, usize), ours: &RgbImage, golden: &RgbImage) -> Vec<String> {
    let layer = parts(name).0;
    (0..COLUMNS * ROWS)
        .filter(|index| layer != "wallpaper" || !BEHIND_THE_SCREEN.contains(index))
        .filter_map(|index| {
            let (x, y) = centre(layer, index, size);
            let (got, want) = (ours.get_pixel(x, y).0, golden.get_pixel(x, y).0);
            (0..3)
                .any(|channel| got[channel].abs_diff(want[channel]) > limit(name, want[channel]))
                .then(|| format!("{name} patch {index}: {got:?}, Studio {want:?}"))
        })
        .collect()
}

#[test]
fn pictures_in_a_timeline_use_their_color_profile_like_studio() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &SHARED) else {
        return;
    };
    assert_eq!(goldens.cases.len(), 24);
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        let out = folder.path().join(name);
        render(&plan(name, &goldens.root, goldens.size), &numbers, &out);
        for (frame, golden) in frames {
            let ours = image::open(out.join(format!("frame-{frame:06}.png")))
                .unwrap()
                .to_rgb8();
            failures.extend(compare(name, goldens.size, &ours, golden));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
