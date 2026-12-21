use std::path::Path;

use image::RgbImage;
use serde_json::{Map, Value, json};

use super::camera_parity_tests as camera;
use super::cursor_parity_tests as cursor;
use super::h264::Clip;
use super::linear::{Affine, FrameTime, Layer as Overlay, LinearCanvas, Output};
use super::parity_support::{Goldens, compare_images, goldens};
use super::timeline::{Plan, changed_ranges, draw_overlays};
use super::transition_layer::zoom_view;
use crate::spec::validate;

const LENGTH: u64 = 90;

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

fn base(goldens: &Goldens, sources: Value) -> Value {
    let (width, height) = goldens.size;
    json!({
        "version": 2,
        "canvas": {"width": width, "height": height, "fps": {"num": 30, "den": 1}, "frames": LENGTH},
        "sources": sources,
        "clips": [{"source": "screen", "start": 0, "end": LENGTH, "mute": true}],
    })
}

fn rendered(name: &str, plan: &Value, frames: &[(u64, RgbImage)], folder: &Path) -> u8 {
    let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
    let out = folder.join(name);
    render(plan, &numbers, &out);
    let pairs: Vec<(u64, RgbImage, &RgbImage)> = frames
        .iter()
        .map(|(frame, golden)| {
            let ours = image::open(out.join(format!("frame-{frame:06}.png")))
                .unwrap()
                .to_rgb8();
            (*frame, ours, golden)
        })
        .collect();
    compare_images(name, &pairs)
}

#[test]
fn timeline_render_draws_the_cursor_like_studio() {
    let Some(goldens) = goldens(
        &cursor::fixture(),
        cursor::FROZEN,
        &["screen.mov", "screen.mov.cursor.json"],
    ) else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let sources =
        json!([{"id": "screen", "path": goldens.root.join("screen.mov"), "kind": "video"}]);
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let mut plan = base(&goldens, sources.clone());
        plan["cursor"] = cursor::plan(name);
        let worst = rendered(name, &plan, frames, folder.path());
        if worst > 2 {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn timeline_render_draws_the_camera_like_studio() {
    let Some(goldens) = goldens(
        &camera::fixture(),
        camera::FROZEN,
        &["screen.mov", "camera.mov"],
    ) else {
        return;
    };
    let root = &goldens.root;
    let clip = Clip::open(&root.join("camera.mov")).unwrap();
    let camera_size = (clip.width as f64, clip.height as f64);
    let canvas = (goldens.size.0 as f64, goldens.size.1 as f64);
    let folder = tempfile::tempdir().unwrap();
    let sources = json!([
        {"id": "screen", "path": root.join("screen.mov"), "kind": "video"},
        {"id": "camera", "path": root.join("camera.mov"), "kind": "video"},
    ]);
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let mut plan = base(&goldens, sources.clone());
        plan["camera"] = camera::plan(name, canvas, camera_size, LENGTH);
        let worst = rendered(name, &plan, frames, folder.path());
        if worst > 2 {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn layered(extra: &Value) -> Value {
    let mut plan = json!({
        "version": 2,
        "canvas": {"width": 64, "height": 48, "fps": {"num": 30, "den": 1}, "frames": 30},
        "sources": [
            {"id": "screen", "path": "screen.mov", "kind": "video"},
            {"id": "webcam", "path": "webcam.mov", "kind": "video"},
            {"id": "logo", "path": "logo.png", "kind": "image"},
            {"id": "music", "path": "music.m4a", "kind": "audio"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": 30, "mute": true}]
    });
    for (key, value) in extra.as_object().unwrap() {
        plan[key] = value.clone();
    }
    plan
}

fn problem(extra: &Value) -> String {
    match Plan::parse(&layered(extra)).and_then(Plan::resolve) {
        Ok(_) => String::new(),
        Err(error) => format!("{error:#}"),
    }
}

fn feed() -> Value {
    json!({"source": "webcam", "follows": "screen", "offset": 0.1, "rect": {"x": 40, "y": 30, "width": 20, "height": 15}})
}

#[test]
fn plans_without_layers_resolve_as_before() {
    let timeline = Plan::parse(&layered(&json!({})))
        .and_then(Plan::resolve)
        .unwrap();
    assert_eq!((timeline.cursor, timeline.camera), (None, None));
    assert!(problem(&json!({"cursors": {}})).contains("cursors"));
}

#[test]
fn version_one_plans_refuse_the_layers() {
    let older = |extra: Value| {
        let mut plan = layered(&extra);
        plan["version"] = json!(1);
        format!(
            "{:#}",
            Plan::parse(&plan).and_then(Plan::resolve).unwrap_err()
        )
    };
    let cursor = older(json!({"cursor": {"tracks": [{"source": "screen"}]}}));
    assert!(
        cursor.contains("`cursor` needs `plan.version` 2"),
        "{cursor}"
    );
    let camera = older(json!({"camera": {"feeds": [feed()]}}));
    assert!(
        camera.contains("`camera` needs `plan.version` 2"),
        "{camera}"
    );
}

struct Square;

impl Overlay for Square {
    fn active(&self, _time: FrameTime) -> bool {
        true
    }

    fn draw(&self, _time: FrameTime, canvas: &mut LinearCanvas) -> anyhow::Result<()> {
        canvas.rows(4..6, |_, row| {
            for pixel in &mut row[4..6] {
                *pixel = [1.0, 1.0, 1.0, 1.0];
            }
        });
        Ok(())
    }
}

struct Zoom;

impl Overlay for Zoom {
    fn active(&self, _time: FrameTime) -> bool {
        true
    }

    fn view(&self, _time: FrameTime) -> Option<Affine> {
        Some(zoom_view((10, 10), 2.0))
    }

    fn draw(&self, _time: FrameTime, _canvas: &mut LinearCanvas) -> anyhow::Result<()> {
        Ok(())
    }
}

#[test]
fn overlays_draw_through_the_zoom_view() {
    let time = FrameTime {
        frame: 0,
        seconds: 0.0,
    };
    let overlays: [&dyn Overlay; 2] = [&Square, &Zoom];
    let mut plain = LinearCanvas::blank(10, 10, Output::Rec709);
    draw_overlays(&mut plain, &overlays, time, None).unwrap();
    let lit = |canvas: &LinearCanvas| {
        (0..10)
            .flat_map(|y| (0..10).map(move |x| (x, y)))
            .filter(|&(x, y)| canvas.pixel(x, y)[3] > 0.99)
            .collect::<Vec<_>>()
    };
    assert_eq!(lit(&plain), vec![(4, 4), (5, 4), (4, 5), (5, 5)]);
    let mut zoomed = LinearCanvas::blank(10, 10, Output::Rec709);
    draw_overlays(&mut zoomed, &overlays, time, Some(zoom_view((10, 10), 2.0))).unwrap();
    assert_eq!(lit(&zoomed).len(), 4);
    let covered = (0..10)
        .flat_map(|y| (0..10).map(move |x| (x, y)))
        .filter(|&(x, y)| zoomed.pixel(x, y)[3] > 0.0)
        .count();
    assert!(covered >= 16, "{covered}");
    let [x, y] = [3, 3];
    assert!(zoomed.pixel(x, y)[3] > 0.0 && plain.pixel(x, y)[3] == 0.0);
}

#[test]
fn cursor_plans_are_checked_when_the_plan_resolves() {
    let ok = json!({"cursor": {"tracks": [{"source": "screen"}], "highlight": true}});
    assert_eq!(problem(&ok), "");
    assert!(problem(&json!({"cursor": {"tracks": []}})).contains("at least one track"));
    assert!(
        problem(&json!({"cursor": {"tracks": [{"source": "logo"}]}}))
            .contains("no video source has the id `logo`")
    );
    assert!(problem(&json!({"cursor": {"tracks": [{"source": "music"}]}})).contains("`music`"));
    assert!(
        problem(&json!({"cursor": {"tracks": [{"source": "screen"}], "scale": 5}}))
            .contains("`cursor.scale`")
    );
    assert!(
        problem(&json!({"cursor": {"tracks": [{"source": "screen"}, {"source": "screen"}]}}))
            .contains("another track")
    );
    assert!(
        problem(&json!({"cursor": {"tracks": [{"source": "screen"}], "size": 2}})).contains("size")
    );
}

#[test]
fn camera_plans_are_checked_when_the_plan_resolves() {
    assert_eq!(problem(&json!({"camera": {"feeds": [feed()]}})), "");
    assert!(problem(&json!({"camera": {"feeds": []}})).contains("at least one feed"));
    let mut wrong = feed();
    wrong["follows"] = json!("logo");
    assert!(
        problem(&json!({"camera": {"feeds": [wrong]}}))
            .contains("no video source has the id `logo`")
    );
    let mut bare = feed();
    bare.as_object_mut().unwrap().remove("rect");
    assert!(problem(&json!({"camera": {"feeds": [bare.clone()]}})).contains("`rect`"));
    assert_eq!(
        problem(&json!({"camera": {"feeds": [bare], "layout": "none"}})),
        ""
    );
    assert!(
        problem(
            &json!({"camera": {"feeds": [feed()], "mask": {"shape": "rounded", "radius": 80}}})
        )
        .contains("`camera.mask.radius`")
    );
    assert!(
        problem(&json!({"camera": {"feeds": [feed()], "shadow": -1}})).contains("`camera.shadow`")
    );
    assert!(
        problem(&json!({"camera": {"feeds": [feed()], "fullscreen": [{"start": 9, "end": 3}]}}))
            .contains("after `start`")
    );
}

#[test]
fn layer_changes_rerender_everything_and_previews_scale_the_camera() {
    let resolve = |extra: &Value| {
        Plan::parse(&layered(extra))
            .and_then(Plan::resolve)
            .unwrap()
    };
    let plain = resolve(&json!({}));
    let with_camera = resolve(&json!({"camera": {"feeds": [feed()]}}));
    let with_cursor = resolve(&json!({"cursor": {"tracks": [{"source": "screen"}]}}));
    assert_eq!(changed_ranges(&plain, &plain), Vec::<[u64; 2]>::new());
    assert_eq!(changed_ranges(&plain, &with_camera), vec![[0, 30]]);
    assert_eq!(changed_ranges(&plain, &with_cursor), vec![[0, 30]]);
    let half = with_camera.fitted((32, 24));
    let rect = &half.camera.unwrap()["feeds"][0]["rect"];
    assert_eq!(
        rect,
        &json!({"x": 20.0, "y": 15.0, "width": 10.0, "height": 7.5})
    );
}
