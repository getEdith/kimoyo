use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::parity_support::{check_cases, goldens};

const FROZEN: &str = "KIMOYO_ZOOM_GOLDENS";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/zoom")
}

fn plan(root: &Path, name: &str) -> Value {
    let zoom = |start: u64, end: u64, scale: f64, x: f64, y: f64| json!({ "start": start, "end": end, "scale": scale, "focus": { "x": x, "y": y } });
    let mut background = "#171b25";
    let mut rect = json!({ "x": 0, "y": 0, "width": 640, "height": 360 });
    let zooms = match name {
        "depth2-center" => json!([zoom(15, 75, 1.5, 0.5, 0.5)]),
        "depth6-corner" => json!([zoom(15, 75, 5.0, 0.9, 0.1)]),
        "connected-pair" => json!([zoom(9, 39, 1.8, 0.3, 0.3), zoom(42, 78, 2.2, 0.7, 0.7)]),
        "auto-cursor" => {
            let mut follow = zoom(15, 75, 1.8, 0.5, 0.5);
            follow["follow_cursor"] = json!(true);
            json!([follow])
        }
        "padded-offcenter" => {
            background = "#101014";
            rect = json!({ "x": 64, "y": 36, "width": 512, "height": 288 });
            json!([zoom(15, 75, 1.5, 0.25, 0.75)])
        }
        other => panic!("no plan for the golden case {other}"),
    };
    json!({
        "version": 2,
        "canvas": {
            "width": 640,
            "height": 360,
            "fps": { "num": 30, "den": 1 },
            "frames": 90,
            "background": background
        },
        "sources": [{ "id": "screen", "path": root.join("screen.mov"), "kind": "video" }],
        "clips": [{ "source": "screen", "start": 0, "end": 90, "rect": rect }],
        "zooms": zooms
    })
}

#[test]
fn timeline_render_zooms_like_studio_goldens() {
    let Some(goldens) = goldens(
        &fixture(),
        FROZEN,
        &["screen.mov", "screen.mov.cursor.json"],
    ) else {
        return;
    };
    check_cases(&goldens, |name| plan(&goldens.root, name));
}
