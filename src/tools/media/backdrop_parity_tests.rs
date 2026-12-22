use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Value, json};

use super::grading_parity_tests::render;
use super::parity_support::{compare_images, goldens};

const FROZEN: &str = "KIMOYO_BACKDROP_GOLDENS";
const LENGTH: u64 = 90;
const STUDIO_BLUR: f64 = 20.0;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/backdrop")
}

fn backdrop(name: &str) -> (&'static str, Value) {
    match name {
        "dark-padding" => ("#101014", json!({"padding": 10})),
        "bright-padding" => ("#3A7BD5", json!({"padding": 6})),
        "rounded-shadow" => (
            "#101014",
            json!({"padding": 10, "radius": 12, "shadow": 40}),
        ),
        "gradient" => ("#7A2CF0", json!({"padding": 8, "gradient": "#7654C4"})),
        "wallpaper" => ("#171b25", json!({"padding": 12, "wallpaper": "wallpaper"})),
        "wallpaper-blur" => (
            "#171b25",
            json!({"padding": 12, "wallpaper": "wallpaper", "blur": STUDIO_BLUR}),
        ),
        other => panic!("no plan for the golden case {other}"),
    }
}

fn plan(name: &str, root: &Path, (width, height): (usize, usize)) -> Value {
    let (background, backdrop) = backdrop(name);
    json!({
        "version": 2,
        "canvas": {
            "width": width, "height": height, "fps": {"num": 30, "den": 1},
            "frames": LENGTH, "background": background
        },
        "sources": [
            {"id": "screen", "path": root.join("screen.mov"), "kind": "video"},
            {"id": "wallpaper", "path": root.join("wallpaper.png"), "kind": "image"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": LENGTH, "mute": true}],
        "backdrop": backdrop,
    })
}

#[test]
fn timeline_render_draws_the_backdrop_like_studio() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &["screen.mov", "wallpaper.png"]) else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        let out = folder.path().join(name);
        render(&plan(name, &goldens.root, goldens.size), &numbers, &out);
        let mut worst = 0;
        for (frame, golden) in frames {
            let path = out.join(format!("frame-{frame:06}.png"));
            let ours: RgbImage = image::open(&path).unwrap().to_rgb8();
            let label = format!("{name} f{frame}");
            worst = worst.max(compare_images(&label, &[(*frame, ours, golden)]));
        }
        if worst > 2 {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
