use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::camera_layer::{layers, studio_rect};
use super::cursor_layer::{FloatRect, Scene, SceneClip};
use super::h264::Clip;
use super::linear::Layer;
use super::parity_support::{compare, goldens, screens};

const RATE: (u32, u32) = (30, 1);
const OFFSET: f64 = 0.1;
const FROZEN: &str = "KIMOYO_CAMERA_GOLDENS";
const STRAY_MAX: u8 = 4;
const STRAY_PIXELS: usize = 24;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/camera")
}

fn scene(root: &Path, width: usize, height: usize, length: u64) -> Scene {
    Scene {
        width,
        height,
        rate: RATE,
        videos: vec![
            ("screen".to_owned(), root.join("screen.mov")),
            ("camera".to_owned(), root.join("camera.mov")),
        ],
        clips: vec![SceneClip {
            source: "screen".to_owned(),
            start: 0,
            end: length,
            from: 0.0,
            speed: 1.0,
            crop: FloatRect::WHOLE,
            drawn: FloatRect {
                x: 0.0,
                y: 0.0,
                width: width as f64,
                height: height as f64,
            },
        }],
    }
}

fn plan(name: &str, canvas: (f64, f64), camera: (f64, f64), length: u64) -> Value {
    let (size, position, margin) = match name {
        "circle" => (40.0, (0.2, 0.25), 2.0),
        "square-margin" => (25.0, (0.84, 0.8), 5.0),
        _ => (25.0, (0.84, 0.8), 2.0),
    };
    let rect = studio_rect(canvas, camera, size, position, margin);
    let feeds = json!([{
        "source": "camera",
        "follows": "screen",
        "offset": OFFSET,
        "rect": {"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height}
    }]);
    match name {
        "rectangle" => json!({"feeds": feeds}),
        "rounded-mirrored-shadow" => json!({
            "feeds": feeds,
            "mask": {"shape": "rounded", "radius": 30},
            "mirror": true,
            "shadow": 40
        }),
        "circle" => json!({"feeds": feeds, "mask": {"shape": "circle"}}),
        "square-margin" => json!({"feeds": feeds, "mask": {"shape": "square", "radius": 12}}),
        "fullscreen" => json!({
            "feeds": feeds,
            "fullscreen": [{"start": 30, "end": 60, "window": {"start": 0, "end": length}}]
        }),
        other => panic!("no plan for the golden case {other}"),
    }
}

#[test]
fn camera_layers_match_studio_goldens() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &["screen.mov", "camera.mov"]) else {
        return;
    };
    let root = &goldens.root;
    let (width, height) = goldens.size;
    let all: Vec<u64> = goldens
        .cases
        .values()
        .flatten()
        .map(|(frame, _)| *frame)
        .collect();
    let length = all.iter().max().map_or(1, |last| last + 1).max(90);
    let screens = screens(&root.join("screen.mov"), &all, RATE);
    let camera = Clip::open(&root.join("camera.mov")).unwrap();
    let camera_size = (camera.width as f64, camera.height as f64);
    let scene = scene(root, width, height, length);
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let plan = plan(name, (width as f64, height as f64), camera_size, length);
        let drawn = layers(&plan, &scene).unwrap();
        let drawn: Vec<&dyn Layer> = drawn.iter().map(Box::as_ref).collect();
        let parity = compare(name, frames, &screens, RATE, &drawn);
        if parity.worst > STRAY_MAX || parity.above_two > STRAY_PIXELS {
            failures.push(format!(
                "{name} max {}, {} pixels over 2",
                parity.worst, parity.above_two
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
