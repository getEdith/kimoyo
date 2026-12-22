use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::cursor_layer::{FloatRect, SPRITE, Scene, SceneClip, layers};
use super::linear::Layer;
use super::parity_support::{compare, goldens, screens};

const RATE: (u32, u32) = (30, 1);
pub(super) const FROZEN: &str = "KIMOYO_CURSOR_GOLDENS";

pub(super) fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/cursor")
}

fn scene(root: &Path, width: usize, height: usize, length: u64) -> Scene {
    Scene {
        width,
        height,
        rate: RATE,
        videos: vec![("screen".to_owned(), root.join("screen.mov"))],
        clips: vec![SceneClip {
            source: "screen".to_owned(),
            start: 0,
            end: length,
            from: 0.0,
            speed: 1.0,
            crop: FloatRect::WHOLE,
            layer: 0,
            drawn: FloatRect {
                x: 0.0,
                y: 0.0,
                width: width as f64,
                height: height as f64,
            },
        }],
    }
}

pub(super) fn plan(name: &str) -> Value {
    let track = json!([{ "source": "screen" }]);
    match name {
        "pointer" => json!({"tracks": track, "scale": 1, "smooth": false, "highlight": true}),
        "large-smooth" => json!({"tracks": track, "scale": 2.5, "smooth": true}),
        "halo-only" => json!({"tracks": track, "pointer": false, "highlight": true}),
        other => panic!("no plan for the golden case {other}"),
    }
}

#[test]
fn cursor_layers_match_studio_goldens() {
    let Some(goldens) = goldens(
        &fixture(),
        FROZEN,
        &["screen.mov", "screen.mov.cursor.json"],
    ) else {
        return;
    };
    let root = &goldens.root;
    assert_eq!(
        std::fs::read(root.join("sprite/pointer-64x96-rgba-premultiplied.raw")).unwrap(),
        SPRITE,
        "the embedded pointer sprite differs from the golden one"
    );
    let (width, height) = goldens.size;
    let all: Vec<u64> = goldens
        .cases
        .values()
        .flatten()
        .map(|(frame, _)| *frame)
        .collect();
    let length = all.iter().max().map_or(1, |last| last + 1);
    let screens = screens(&root.join("screen.mov"), &all, RATE);
    let scene = scene(root, width, height, length);
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let (pointer, halo) = layers(&plan(name), &scene).unwrap();
        let drawn: Vec<&dyn Layer> = [&pointer, &halo]
            .into_iter()
            .flatten()
            .map(Box::as_ref)
            .collect();
        let worst = compare(name, frames, &screens, RATE, &drawn);
        if worst > 2 {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
