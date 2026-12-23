use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Map, Value, json};

use super::annotation_layer::layer;
use super::linear::Layer;
use super::parity_support::{check_cases_within, compare, compare_images, goldens, screens};
use crate::spec::validate;

const RATE: (u32, u32) = (30, 1);
const LENGTH: u64 = 60;
const SHARED: [&str; 2] = ["screen.mov", "overlay.png"];
const FROZEN: &str = "KIMOYO_TEXT_GOLDENS";
pub(super) const FROZEN_COMBOS: &str = "KIMOYO_COMBO_GOLDENS";
pub(super) const ZOOMED: &str = "transition-zoom-";

const GOLDEN_MACOS: u64 = 27;

fn macos_major() -> Option<u64> {
    let version =
        plist::Value::from_file("/System/Library/CoreServices/SystemVersion.plist").ok()?;
    let product = version
        .as_dictionary()?
        .get("ProductVersion")?
        .as_string()?
        .to_owned();
    product.split('.').next()?.parse().ok()
}

pub(super) fn same_text_rendering_as_goldens() -> bool {
    macos_major().is_some_and(|major| major >= GOLDEN_MACOS)
}

fn matches_studio(name: &str, worst: u8) -> bool {
    let strict =
        cfg!(target_os = "macos") && (name == "overlays" || same_text_rendering_as_goldens());
    !strict || worst <= 2
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/text")
}

pub(super) fn shown(start: u64, end: u64, position: (f64, f64), size: (f64, f64)) -> Value {
    json!({
        "start": start,
        "end": end,
        "position": {"x": position.0, "y": position.1},
        "size": {"width": size.0, "height": size.1},
    })
}

pub(super) fn with(mut base: Value, key: &str, value: Value) -> Value {
    base[key] = value;
    base
}

pub(super) fn annotations(name: &str) -> Value {
    let caption = (60.0, 12.0);
    let overlay = (25.0, 16.0);
    match name {
        "text-default" => json!([with(
            shown(9, 52, (50.0, 80.0), caption),
            "text",
            json!({"content": "Plan golden 42"})
        )]),
        "text-plate" => json!([with(
            shown(9, 52, (30.0, 20.0), caption),
            "text",
            json!({
                "content": "Plate and color",
                "color": "#FFD000",
                "background": "#202040",
                "font_size": 48
            })
        )]),
        "text-highlight-words" => json!([with(
            shown(0, 61, (50.0, 80.0), caption),
            "text",
            json!({"content": "one two three four", "highlight": true})
        )]),
        "caption-styled" => json!([with(
            shown(9, 52, (50.0, 80.0), caption),
            "text",
            json!({
                "content": "Styled caption with outline",
                "style": {
                    "canvas_width": 640,
                    "canvas_height": 360,
                    "font_family": "Arial",
                    "font_style": "Bold Italic",
                    "font_size": 30,
                    "line_advance": 38,
                    "alignment": "center",
                    "anchor": "top",
                    "x": 320,
                    "y": 250,
                    "width": 560,
                    "fill": "#ffffff",
                    "outline": {"width": 2, "color": "rgba(0, 0, 0, 0.8)"},
                    "shadow": {"x": 2, "y": 3, "blur": 4, "stroke_width": 0, "color": "#000000"},
                    "gradient": {
                        "start_y": 220,
                        "end_y": 360,
                        "stops": [
                            {"location": 0, "color": "rgba(0, 0, 0, 0)"},
                            {"location": 1, "color": "rgba(0, 0, 0, 0.6)"}
                        ]
                    }
                }
            })
        )]),
        "overlays" => json!([
            with(
                shown(9, 52, (25.0, 30.0), overlay),
                "blur",
                json!({"mode": "mosaic", "amount": 16})
            ),
            with(
                shown(9, 52, (75.0, 30.0), overlay),
                "blur",
                json!({"mode": "gaussian", "amount": 12})
            ),
            with(
                shown(9, 52, (30.0, 75.0), overlay),
                "arrow",
                json!({"color": "#34B27B"})
            ),
            with(
                shown(9, 52, (75.0, 75.0), overlay),
                "image",
                json!({"source": "overlay"})
            ),
        ]),
        other => panic!("no plan for the golden case {other}"),
    }
}

fn images(root: &Path) -> Vec<(String, PathBuf)> {
    vec![("overlay".to_owned(), root.join("overlay.png"))]
}

#[test]
fn annotation_layers_match_studio_goldens() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &SHARED) else {
        return;
    };
    let root = &goldens.root;
    let all: Vec<u64> = goldens
        .cases
        .values()
        .flatten()
        .map(|(frame, _)| *frame)
        .collect();
    let screens = screens(&root.join("screen.mov"), &all, RATE);
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let drawn = layer(
            &annotations(name),
            &images(root),
            goldens.size,
            RATE,
            LENGTH + 1,
            crate::tools::image::profile::Space::Srgb,
        )
        .unwrap();
        let drawn: Vec<&dyn Layer> = drawn.iter().map(AsRef::as_ref).collect();
        let worst = compare(name, frames, &screens, RATE, &drawn);
        if !matches_studio(name, worst) {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn plan(name: &str, root: &Path, (width, height): (usize, usize)) -> Value {
    json!({
        "version": 2,
        "canvas": {
            "width": width, "height": height, "fps": {"num": 30, "den": 1},
            "frames": LENGTH + 1, "background": "#171b25"
        },
        "sources": [
            {"id": "screen", "path": root.join("screen.mov"), "kind": "video"},
            {"id": "overlay", "path": root.join("overlay.png"), "kind": "image"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": LENGTH + 1, "mute": true}],
        "annotations": annotations(name),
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

#[test]
fn timeline_render_draws_annotations_like_studio() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &SHARED) else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        let out = folder.path().join(name);
        render(&plan(name, &goldens.root, goldens.size), &numbers, &out);
        let pairs: Vec<(u64, RgbImage, &RgbImage)> = frames
            .iter()
            .map(|(frame, golden)| {
                let ours = image::open(out.join(format!("frame-{frame:06}.png")))
                    .unwrap()
                    .to_rgb8();
                (*frame, ours, golden)
            })
            .collect();
        let worst = compare_images(name, &pairs);
        if !matches_studio(name, worst) {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn zoomed_annotations(name: &str) -> Value {
    let box_blurred =
        |blur: Value| json!([with(shown(9, 52, (30.0, 35.0), (25.0, 16.0)), "blur", blur)]);
    match name.trim_start_matches(ZOOMED) {
        "gaussian" => box_blurred(json!({"mode": "gaussian", "amount": 12})),
        "mosaic" => box_blurred(json!({"mode": "mosaic", "amount": 16})),
        "caption" => annotations("caption-styled"),
        "text" => annotations("text-default"),
        other => panic!("no plan for the golden case {other}"),
    }
}

pub(super) fn zoomed_plan(root: &Path, name: &str) -> Value {
    json!({
        "version": 2,
        "canvas": {"width": 640, "height": 360, "fps": {"num": 30, "den": 1}, "frames": 90},
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": [
            {"source": "screen", "start": 0, "end": 30, "in": 0, "mute": true},
            {"source": "screen", "start": 30, "end": 90, "in": 1, "mute": true}
        ],
        "transitions": [{"at": 30, "kind": "zoom", "duration": 0.6}],
        "annotations": zoomed_annotations(name),
    })
}

#[test]
fn annotations_follow_a_zoom_transition_like_studio() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/annotation-transitions");
    let Some(mut goldens) = goldens(&fixture, FROZEN_COMBOS, &["screen.mov"]) else {
        return;
    };
    goldens.cases.retain(|name, _| name.starts_with(ZOOMED));
    assert_eq!(goldens.cases.len(), 4);
    check_cases_within(
        &goldens,
        |name| zoomed_plan(&goldens.root, name),
        |name, worst| {
            let drawn_text = name.ends_with("caption") || name.ends_with("text");
            worst <= 2 || (drawn_text && !same_text_rendering_as_goldens())
        },
    );
}
