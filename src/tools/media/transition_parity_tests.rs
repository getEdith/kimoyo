use std::path::Path;

use serde_json::{Value, json};

use super::parity_support::{check_cases, goldens};

const FROZEN: &str = "KIMOYO_TRANSITION_GOLDENS";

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

#[test]
fn timeline_render_draws_transitions_like_studio_goldens() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/transitions");
    let Some(goldens) = goldens(&fixture, FROZEN, &["screen.mov"]) else {
        return;
    };
    check_cases(&goldens, |name| plan(&goldens.root, name));
}
