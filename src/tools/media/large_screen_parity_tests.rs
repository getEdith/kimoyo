use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::parity_support::{check_cases, goldens};

const FROZEN: &str = "KIMOYO_LARGE_SCREEN_GOLDENS";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/large-screen")
}

fn plan(root: &Path, name: &str) -> Value {
    let zooms = match name {
        "large-screen" => json!([]),
        "large-screen-zoom" => {
            json!([{ "start": 15, "end": 75, "scale": 1.25, "focus": { "x": 0.3, "y": 0.4 } }])
        }
        other => panic!("no plan for the golden case {other}"),
    };
    json!({
        "version": 2,
        "canvas": {
            "width": 1920,
            "height": 1080,
            "fps": { "num": 30, "den": 1 },
            "frames": 90,
            "background": "#171b25"
        },
        "sources": [{ "id": "screen", "path": root.join("screen.mov"), "kind": "video" }],
        "clips": [{ "source": "screen", "start": 0, "end": 90 }],
        "zooms": zooms
    })
}

#[test]
fn timeline_render_shrinks_a_large_screen_like_studio_goldens() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &["screen.mov"]) else {
        return;
    };
    check_cases(&goldens, |name| plan(&goldens.root, name));
}
