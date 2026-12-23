use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::codecs::prores;
use super::h264::{Clip, Frames, Picture, Signal};
use super::linear::{Planes, chroma_at, linear_to_video_gamma, srgb_to_linear, ycbcr_at};
use super::timeline::{Media, Plan, render_wide, to_rgb};
use super::wide_picture::{Depth, Image, Subsampling, WidePicture};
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

fn first_wide(path: &Path) -> WidePicture {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    let frames = clip
        .run_full_depth(&jobs, 1, &|_, frames: &mut Frames<'_, Image>| frames.next())
        .unwrap();
    match frames.into_iter().flatten().next() {
        Some((_, Image::Wide(picture))) => picture,
        _ => panic!("{} is not deeper than 8 bits", path.display()),
    }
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

fn fine_ramp(path: &Path) -> PathBuf {
    image::ImageBuffer::from_fn(512, 64, |x, _| {
        let level = 20_000 + x as u16 * 32;
        image::Rgb([level, level, level])
    })
    .save(path)
    .unwrap();
    path.to_path_buf()
}

fn filling(source: &Path, kind: &str, (width, height): (u32, u32)) -> Value {
    let mut plan = card(width, height, "#203040");
    plan["sources"] = json!([{ "id": "source", "path": source, "kind": kind }]);
    plan["clips"] =
        json!([{ "source": "source", "start": 0, "end": 4, "fit": "stretch", "mute": true }]);
    plan
}

fn composed(plan: &Value, depth: u8, subsampling: Subsampling) -> WidePicture {
    let timeline = Plan::parse(plan).unwrap().resolve().unwrap();
    let media = Media::open(&timeline, None).unwrap();
    let mut made = None;
    render_wide(
        &timeline,
        &media,
        &[0],
        (depth, subsampling),
        &mut |_, picture| {
            made = Some(picture);
            Ok(())
        },
    )
    .unwrap();
    made.unwrap()
}

fn through_prores(picture: WidePicture, profile: filmcraft_prores::Profile) -> WidePicture {
    let mut frame = filmcraft_prores::Frame::new(
        picture.width as u32,
        picture.height as u32,
        profile.chroma(),
        picture.depth,
        false,
    );
    (frame.y, frame.cb, frame.cr) = (picture.y, picture.u, picture.v);
    let sample =
        filmcraft_prores::Encoder::new(profile, picture.width as u32, picture.height as u32)
            .encode(&frame)
            .unwrap();
    match prores(&sample, 0, Depth::Full).unwrap().0 {
        Image::Wide(picture) => picture,
        Image::Eight(_) => panic!("ProRes was decoded at 8 bits"),
    }
}

fn between_8_bit_codes(plane: &[u16], depth: u8) -> f64 {
    let step = 1u16 << (depth - 8);
    let between = plane.iter().filter(|value| **value % step != 0).count();
    between as f64 / plane.len() as f64
}

fn assert_fine_ramp(picture: &WidePicture, tolerance: f64) {
    let scale = f64::from(1u16 << (picture.depth - 8));
    for (at, value) in picture.y.iter().enumerate() {
        let x = at % picture.width;
        let level = (20_000.0 + x as f32 * 32.0) / 65_535.0;
        let shown = f64::from(linear_to_video_gamma(srgb_to_linear(level)));
        let ideal = (16.0 + 219.0 * shown) * scale;
        assert!(
            (f64::from(*value) - ideal).abs() <= tolerance,
            "{x}: {value} is not {ideal}"
        );
    }
    let share = between_8_bit_codes(&picture.y, picture.depth);
    assert!(share > 0.6, "{share}");
}

#[test]
fn prores_frames_carry_levels_that_8_bits_cannot() {
    let dir = tempfile::tempdir().unwrap();
    let ramp = fine_ramp(&dir.path().join("ramp.png"));
    let plan = filling(&ramp, "image", (512, 64));
    for (profile, depth, subsampling) in [
        (filmcraft_prores::Profile::Standard, 10, Subsampling::Yuv422),
        (filmcraft_prores::Profile::Hq, 10, Subsampling::Yuv422),
        (filmcraft_prores::Profile::P4444, 12, Subsampling::Yuv444),
    ] {
        let made = composed(&plan, depth, subsampling);
        assert_eq!((made.depth, made.subsampling), (depth, subsampling));
        assert_fine_ramp(&made, 1.0);
        let decoded = through_prores(made, profile);
        assert_eq!((decoded.depth, decoded.subsampling), (depth, subsampling));
        assert_fine_ramp(&decoded, 4.0);
    }
}

#[test]
fn prores_keeps_the_depth_of_10_bit_video() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-prores.mov");
    let original = first_wide(&source);
    let size = (original.width as u32, original.height as u32);
    let made = composed(&filling(&source, "video", size), 10, Subsampling::Yuv422);
    let shown: Vec<usize> = (0..original.y.len())
        .filter(|at| {
            ycbcr_at(&original, at % original.width, at / original.width)
                .iter()
                .all(|channel| (0.0..=1.0).contains(channel))
        })
        .collect();
    let fine = shown
        .iter()
        .filter(|&&at| !original.y[at].is_multiple_of(4))
        .count();
    assert!(fine > 200, "{fine} of {}", shown.len());
    let colors = Clip::open(&source).unwrap().source_colors.unwrap();
    let converted = |at: usize| {
        let (column, row) = (at % original.width, at / original.width);
        let (across, down) = original.chroma_steps();
        let x = (column as f32 + 0.5) / across - 0.5;
        let y = (row as f32 + 0.5) / down - 0.5;
        let chroma = original.chroma_size();
        let [r, g, b] = colors.rgb([
            original.luma(at),
            chroma_at(|at| original.blue(at), chroma, x, y),
            chroma_at(|at| original.red(at), chroma, x, y),
        ]);
        f64::from(16.0 + 219.0 * (0.2126 * r + 0.7152 * g + 0.0722 * b)) * 4.0
    };
    let apart = shown
        .iter()
        .map(|&at| (f64::from(made.y[at]) - converted(at)).abs())
        .fold(0.0, f64::max);
    assert!(apart <= 1.0, "{apart}");
    let larger = filling(&source, "video", (size.0 * 2, size.1 * 2));
    let scaled = composed(&larger, 10, Subsampling::Yuv422);
    assert!(between_8_bit_codes(&scaled.y, 10) > 0.05);
}

#[test]
fn prores_4444_keeps_full_chroma() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stripes.png");
    image::RgbImage::from_fn(64, 32, |x, _| {
        image::Rgb(if x % 2 == 0 {
            [200, 40, 40]
        } else {
            [40, 40, 200]
        })
    })
    .save(&path)
    .unwrap();
    let plan = filling(&path, "image", (64, 32));
    let full = composed(&plan, 12, Subsampling::Yuv444);
    let half = composed(&plan, 10, Subsampling::Yuv422);
    assert_eq!(full.u.len(), 64 * 32);
    assert!(full.u[1].abs_diff(full.u[0]) > 1000, "{:?}", &full.u[..2]);
    assert_eq!(half.u.len(), 32 * 32);
    assert!(half.u[1].abs_diff(half.u[0]) <= 1, "{:?}", &half.u[..2]);
}

#[test]
fn bit_depths_must_fit_the_codec() {
    let plan = card(64, 48, "#203040");
    for (settings, part) in [
        (json!({ "bit_depth": "10" }), "`bit_depth` 10"),
        (json!({ "bit_depth": "12" }), "`bit_depth` 12"),
    ] {
        let message = refused(&plan, settings);
        assert!(message.contains(part), "{message}");
    }
}

fn tagged(plan: &Value, output: &Path, color: &str) -> (Signal, [u8; 3]) {
    let report = render(
        plan,
        json!({ "output_color": color, "output": output, "overwrite": true, "quality": "high" }),
    )
    .unwrap();
    if color != "canvas" {
        assert_eq!(report.data["color"], json!(color));
    }
    let picture = decoded(output).remove(0);
    (
        Clip::open(output).unwrap().signal,
        to_rgb(&picture).unwrap().get_pixel(32, 24).0,
    )
}

#[test]
fn the_output_colour_converts_and_tags_whatever_the_plan_says() {
    let dir = tempfile::tempdir().unwrap();
    let red = dir.path().join("red.png");
    image::RgbImage::from_pixel(64, 48, image::Rgb([255, 0, 0]))
        .save(&red)
        .unwrap();
    for ext in ["mp4", "mov"] {
        let output = dir.path().join(format!("card.{ext}"));
        for canvas in ["rec709", "display-p3"] {
            let mut plan = filling(&red, "image", (64, 48));
            plan["canvas"]["color"] = json!(canvas);
            for (color, codes, expected) in [
                ("rec709", (1, 1, 1), [255, 0, 0]),
                ("display-p3", (12, 13, 1), [234, 51, 35]),
            ] {
                let (signal, pixel) = tagged(&plan, &output, color);
                assert_eq!(
                    (signal.primaries, signal.transfer, signal.matrix),
                    codes,
                    "{canvas} to {color} in {ext}"
                );
                for (found, wanted) in pixel.into_iter().zip(expected) {
                    assert!(
                        found.abs_diff(wanted) <= 3,
                        "{canvas} to {color} in {ext}: {pixel:?}"
                    );
                }
            }
            let (signal, _) = tagged(&plan, &output, "canvas");
            assert_eq!(signal.primaries, if canvas == "rec709" { 1 } else { 12 });
        }
    }
    let message = refused(
        &card(64, 48, "#203040"),
        json!({ "mode": "audio", "output_color": "rec709" }),
    );
    assert!(message.contains("`output_color`"), "{message}");
}

#[cfg(target_os = "macos")]
#[test]
fn prores_is_written_at_the_depth_of_its_format() {
    let dir = tempfile::tempdir().unwrap();
    let ramp = fine_ramp(&dir.path().join("ramp.png"));
    let plan = filling(&ramp, "image", (512, 64));
    for (profile, depth) in [("422", 10), ("422-hq", 10), ("4444", 12)] {
        for (color, primaries) in [("rec709", 1), ("display-p3", 12)] {
            let output = dir.path().join(format!("{profile}-{color}.mov"));
            let report = render(
                &plan,
                json!({
                    "codec": "prores",
                    "prores_profile": profile,
                    "output_color": color,
                    "output": output,
                }),
            )
            .unwrap();
            assert_eq!(report.data["bit_depth"], json!(depth));
            assert_eq!(Clip::open(&output).unwrap().signal.primaries, primaries);
            let picture = first_wide(&output);
            assert_eq!(picture.depth, depth);
            if color == "rec709" {
                assert_fine_ramp(&picture, 6.0);
            } else {
                assert!(between_8_bit_codes(&picture.y, depth) > 0.6);
            }
        }
    }
}
