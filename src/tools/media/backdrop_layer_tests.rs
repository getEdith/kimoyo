use serde_json::{Value, json};

use super::super::clip_effects::{Effects, Place, clip_placement};
use super::super::timeline::{Plan, Rect, Scaling};
use super::*;

fn plan(version: u32, backdrop: &Value) -> Value {
    json!({
        "version": version,
        "canvas": {"width": 64, "height": 36, "fps": {"num": 30, "den": 1}, "frames": 30, "background": "#3A7BD5"},
        "sources": [
            {"id": "screen", "path": "screen.mov", "kind": "video"},
            {"id": "paper", "path": "paper.png", "kind": "image"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": 30, "mute": true}],
        "backdrop": backdrop,
    })
}

fn error(version: u32, backdrop: &Value) -> String {
    Plan::parse(&plan(version, backdrop))
        .and_then(Plan::resolve)
        .unwrap_err()
        .to_string()
}

fn white(width: usize, height: usize) -> Picture {
    Picture {
        width,
        height,
        y: vec![235; width * height],
        u: vec![128; width.div_ceil(2) * height.div_ceil(2)],
        v: vec![128; width.div_ceil(2) * height.div_ceil(2)],
    }
}

fn grey(width: usize, height: usize) -> LinearCanvas {
    let mut canvas = LinearCanvas::blank(width, height, Output::Rec709);
    solid(&mut canvas, [0.5; 3]);
    canvas
}

fn close(left: [f32; 4], right: [f32; 3]) -> bool {
    (0..3).all(|channel| (left[channel] - right[channel]).abs() < 1e-3)
}

#[test]
fn version_one_plans_refuse_the_backdrop() {
    let message = error(1, &json!({"padding": 10}));
    assert!(
        message.contains("`backdrop` needs `plan.version` 2"),
        "{message}"
    );
}

#[test]
fn backdrop_values_are_checked() {
    let cases = [
        (
            json!({"padding": 26}),
            "`backdrop.padding` must be from 0 to 25",
        ),
        (
            json!({"radius": 51}),
            "`backdrop.radius` must be from 0 to 50",
        ),
        (
            json!({"shadow": -1}),
            "`backdrop.shadow` must be from 0 to 100",
        ),
        (
            json!({"blur": 1001}),
            "`backdrop.blur` must be from 0 to 1000",
        ),
        (
            json!({"gradient": "nope"}),
            "`backdrop.gradient` \"nope\" is not a color",
        ),
        (
            json!({"gradient": "#ffffff", "wallpaper": "paper"}),
            "either `gradient` or `wallpaper`, not both",
        ),
        (
            json!({"wallpaper": "missing"}),
            "no source has the id `missing`",
        ),
        (
            json!({"wallpaper": "screen"}),
            "source `screen` must be a picture",
        ),
        (json!({"colour": "#ffffff"}), "unknown field `colour`"),
    ];
    for (backdrop, expected) in cases {
        let message = error(2, &backdrop);
        assert!(message.contains(expected), "{backdrop}: {message}");
    }
}

#[test]
fn a_backdrop_frames_every_clip() {
    let timeline = Plan::parse(&plan(
        2,
        &json!({"padding": 10, "radius": 12, "shadow": 40}),
    ))
    .and_then(Plan::resolve)
    .unwrap();
    let backdrop = timeline.backdrop.as_ref().unwrap();
    let frame = Frame {
        padding: 0.1,
        radius: 12.0,
        shadow: 40.0,
    };
    assert_eq!(backdrop.frame, frame);
    assert_eq!(backdrop.fill, Fill::Color(linear_rgb([0x3A, 0x7B, 0xD5])));
    let effects = timeline.layers[0].effects.as_ref().unwrap();
    assert_eq!(effects.frame, Some(frame));
}

#[test]
fn padding_shrinks_the_clip_about_its_centre() {
    let picture = white(320, 180);
    let effects = Effects {
        frame: Some(Frame {
            padding: 0.1,
            radius: 0.0,
            shadow: 0.0,
        }),
        ..Effects::default()
    };
    let place = Place {
        rect: Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 360,
        },
        fit: Scaling::Fit,
        time: 0.0,
        opacity: 1.0,
    };
    let (forward, _) = clip_placement(&picture, &effects, place, (640, 360));
    let (left, top) = forward.apply(0.0, 0.0);
    let (right, bottom) = forward.apply(320.0, 180.0);
    assert!((left - 64.0).abs() < 1e-3 && (top - 36.0).abs() < 1e-3);
    assert!((right - 576.0).abs() < 1e-3 && (bottom - 324.0).abs() < 1e-3);
}

#[test]
fn the_gradient_runs_from_the_top_left_to_the_bottom_right() {
    let (start, end) = ([0.2, 0.0, 0.8], [0.6, 0.4, 0.0]);
    let backdrop = Backdrop {
        fill: Fill::Gradient(start, end),
        blur: 0.0,
        frame: Frame {
            padding: 0.0,
            radius: 0.0,
            shadow: 0.0,
        },
    };
    let canvas = render(&backdrop, (64, 36), Space::Srgb).unwrap();
    let first = canvas.pixel(0, 0);
    let last = canvas.pixel(63, 35);
    assert!((first[0] - 0.2).abs() < 0.01 && (first[2] - 0.8).abs() < 0.02);
    assert!((last[0] - 0.6).abs() < 0.01 && (last[2] - 0.0).abs() < 0.02);
    let middle = canvas.pixel(31, 17);
    assert!((middle[0] - 0.4).abs() < 0.01, "{middle:?}");
    let corner = canvas.pixel(0, 35)[0];
    assert!(corner > first[0] && corner < middle[0], "{corner}");
}

#[test]
fn blur_keeps_a_flat_colour_flat() {
    let backdrop = Backdrop {
        fill: Fill::Color([0.25, 0.5, 0.75]),
        blur: 50.0,
        frame: Frame {
            padding: 0.0,
            radius: 0.0,
            shadow: 0.0,
        },
    };
    let canvas = render(&backdrop, (48, 32), Space::Srgb).unwrap();
    for (x, y) in [(0, 0), (47, 31), (20, 10)] {
        assert!(close(canvas.pixel(x, y), [0.25, 0.5, 0.75]), "{x},{y}");
        assert!((canvas.pixel(x, y)[3] - 1.0).abs() < 1e-4);
    }
}

#[test]
fn a_wallpaper_fills_the_canvas_centred() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("paper.png");
    let mut paper = image::RgbImage::new(2, 1);
    paper.put_pixel(0, 0, image::Rgb([255, 0, 0]));
    paper.put_pixel(1, 0, image::Rgb([0, 0, 255]));
    paper.save(&path).unwrap();
    let backdrop = Backdrop {
        fill: Fill::Wallpaper(path),
        blur: 0.0,
        frame: Frame {
            padding: 0.0,
            radius: 0.0,
            shadow: 0.0,
        },
    };
    let canvas = render(&backdrop, (40, 10), Space::Srgb).unwrap();
    let left = canvas.pixel(9, 5);
    let right = canvas.pixel(30, 5);
    assert!(left[0] > 0.9 && left[2] < 0.1, "{left:?}");
    assert!(right[2] > 0.9 && right[0] < 0.1, "{right:?}");
    for (x, y) in [(0, 0), (39, 9), (20, 0)] {
        assert!((canvas.pixel(x, y)[3] - 1.0).abs() < 1e-6, "{x},{y}");
    }
}

#[test]
fn a_missing_wallpaper_is_a_clear_error() {
    let backdrop = Backdrop {
        fill: Fill::Wallpaper(PathBuf::from("/nowhere/paper.png")),
        blur: 0.0,
        frame: Frame {
            padding: 0.0,
            radius: 0.0,
            shadow: 0.0,
        },
    };
    let message = format!(
        "{:#}",
        render(&backdrop, (16, 16), Space::Srgb).unwrap_err()
    );
    assert!(
        message.contains("cannot read the backdrop wallpaper"),
        "{message}"
    );
}

#[test]
fn a_framed_clip_has_rounded_corners_and_a_shadow() {
    let picture = white(32, 18);
    let mut canvas = grey(64, 36);
    let to_source = Affine {
        tx: -16.0,
        ty: -9.0,
        ..Affine::IDENTITY
    };
    let keep = |rgb: [f32; 3]| rgb;
    let framed = Framed {
        picture: &picture,
        to_source,
        source: (0.0, 0.0, 32.0, 18.0),
        opacity: 1.0,
        grade: &keep,
    };
    let frame = Frame {
        padding: 0.0,
        radius: 50.0,
        shadow: 100.0,
    };
    paint_framed(&mut canvas, &framed, frame);
    assert!(close(canvas.pixel(32, 18), [1.0; 3]));
    let corner = canvas.pixel(16, 9);
    assert!(corner[0] < 0.5, "{corner:?}");
    let below = canvas.pixel(32, 27);
    assert!(below[0] < 0.45, "{below:?}");
    assert!(close(canvas.pixel(2, 2), [0.5; 3]));
}

#[test]
fn an_unmasked_frame_paints_the_clip_with_soft_edges() {
    let picture = white(8, 8);
    let mut canvas = grey(16, 16);
    let keep = |rgb: [f32; 3]| rgb;
    let framed = Framed {
        picture: &picture,
        to_source: Affine {
            tx: -0.25,
            ..Affine::IDENTITY
        },
        source: (0.0, 0.0, 8.0, 8.0),
        opacity: 1.0,
        grade: &keep,
    };
    let frame = Frame {
        padding: 0.2,
        radius: 0.0,
        shadow: 0.0,
    };
    paint_framed(&mut canvas, &framed, frame);
    assert!(close(canvas.pixel(4, 4), [1.0; 3]));
    assert!(close(canvas.pixel(12, 12), [0.5; 3]));
    let edge = canvas.pixel(8, 4);
    let expected = Output::Rec709.to_linear(0.25) + 0.5 * 0.75;
    assert!((edge[0] - expected).abs() < 1e-3, "{edge:?}");
    assert!((edge[3] - 1.0).abs() < 1e-4, "{edge:?}");
}
