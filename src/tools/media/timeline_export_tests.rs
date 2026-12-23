use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::h264::{Clip, Frames, Picture};
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn render(plan: &Value, extra: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let Value::Object(mut args) = extra else {
        panic!("the extra arguments are not an object");
    };
    args.insert("plan".to_owned(), Value::String(plan.to_string()));
    (tool.run)(&validate(tool.params, Map::from_iter(args))?)
}

fn refused(plan: &Value, extra: Value) -> String {
    let error = render(plan, extra).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid, "{error:#}");
    format!("{error:#}")
}

fn decoded(path: &Path) -> Vec<Picture> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn gradient(path: &Path) -> PathBuf {
    image::RgbImage::from_fn(200, 120, |x, y| {
        image::Rgb([(x + 40) as u8, (y * 2) as u8, 250 - x as u8])
    })
    .save(path)
    .unwrap();
    path.to_path_buf()
}

fn card(width: u32, height: u32, background: &str) -> Value {
    json!({
        "version": 2,
        "canvas": { "width": width, "height": height, "fps": { "num": 25, "den": 1 }, "frames": 4, "background": background },
        "sources": [],
    })
}

fn layered(picture: &Path, half: bool) -> Value {
    let side = |value: u32| if half { value / 2 } else { value };
    let mut plan = card(side(640), side(360), "#203040");
    plan["sources"] = json!([{ "id": "picture", "path": picture, "kind": "image" }]);
    plan["clips"] = json!([
        { "source": "picture", "start": 0, "end": 4, "fit": "fill" },
        {
            "source": "picture",
            "start": 0,
            "end": 4,
            "opacity": 0.5,
            "rect": { "x": side(400), "y": side(40), "width": side(200), "height": side(120) },
        },
    ]);
    plan["annotations"] = json!([
        { "start": 0, "end": 4, "position": { "x": 30, "y": 30 }, "text": { "content": "Export" } },
        { "start": 0, "end": 4, "position": { "x": 30, "y": 75 }, "arrow": {} },
        { "start": 0, "end": 4, "position": { "x": 75, "y": 75 }, "blur": { "mode": "mosaic", "amount": 16 } },
    ]);
    plan["backdrop"] = json!({ "padding": 6, "radius": 10, "shadow": 40, "gradient": "#7654C4" });
    plan["transitions"] = json!([{ "at": 3, "kind": "zoom", "duration": 0.2 }]);
    plan
}

#[test]
fn a_smaller_output_composes_like_a_plan_of_that_size() {
    let dir = tempfile::tempdir().unwrap();
    let picture = gradient(&dir.path().join("picture.png"));
    let target = |name: &str| dir.path().join(name);
    let files = [target("half.mp4"), target("small.mp4"), target("full.mp4")];
    let report = render(
        &layered(&picture, false),
        json!({ "output_width": 320, "output": files[0] }),
    )
    .unwrap();
    assert_eq!(
        (&report.data["width"], &report.data["height"]),
        (&json!(320), &json!(180))
    );
    render(&layered(&picture, true), json!({ "output": files[1] })).unwrap();
    render(&layered(&picture, false), json!({ "output": files[2] })).unwrap();
    let [half, small, full] = files.map(|path| decoded(&path));
    assert_eq!(half.len(), 4);
    let difference = |a: &Picture, b: &Picture| {
        a.y.iter()
            .chain(&a.u)
            .chain(&a.v)
            .zip(b.y.iter().chain(&b.u).chain(&b.v))
            .map(|(a, b)| a.abs_diff(*b))
            .max()
    };
    for (half, small) in half.iter().zip(&small) {
        assert_eq!((half.width, half.height), (320, 180));
        assert_eq!(difference(half, small), Some(0));
    }
    let shrunk = full[0].clone().scaled(320, 180).unwrap();
    let apart = difference(&half[0], &shrunk);
    assert!(apart > Some(20), "{apart:?}");
}

#[test]
fn the_output_size_keeps_the_canvas_shape() {
    let dir = tempfile::tempdir().unwrap();
    let plan = card(1920, 1080, "#203040");
    let sized = |mut size: Value| {
        size["output"] = json!(dir.path().join("card.mp4"));
        size["overwrite"] = json!(true);
        let report = render(&plan, size).unwrap();
        (
            report.data["width"].as_u64().unwrap(),
            report.data["height"].as_u64().unwrap(),
        )
    };
    assert_eq!(sized(json!({ "output_height": 480 })), (854, 480));
    assert_eq!(sized(json!({ "output_width": 640 })), (640, 360));
    assert_eq!(
        sized(json!({ "output_width": 852, "output_height": 480 })),
        (852, 480)
    );
    for (size, part) in [
        (json!({ "output_width": 641 }), "even number"),
        (json!({ "output_width": 2560 }), "no larger than the canvas"),
        (
            json!({ "output_height": 1082 }),
            "no larger than the canvas",
        ),
        (
            json!({ "output_width": 640, "output_height": 480 }),
            "keep the shape",
        ),
        (
            json!({ "output_width": 640, "mode": "audio" }),
            "applies only to mode video",
        ),
    ] {
        let message = refused(&plan, size);
        assert!(message.contains(part), "{message}");
    }
}
