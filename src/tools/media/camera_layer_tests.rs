use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::cursor_layer::SceneClip;
use super::*;
use crate::spec::validate;

fn span(start: u64, end: u64, from: f64, speed: f64) -> Span {
    Span {
        layer: 0,
        start,
        end,
        from,
        speed,
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> FloatRect {
    FloatRect {
        x,
        y,
        width,
        height,
    }
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "{got} != {want}");
}

#[test]
fn camera_time_follows_the_topmost_screen_clip_minus_the_offset() {
    let timing = Timing {
        spans: vec![span(0, 90, 0.0, 1.0), span(30, 60, 2.0, 2.0)],
        offset: 0.1,
    };
    assert_eq!(timing.camera_seconds(0, (30, 1)), None);
    assert_eq!(timing.camera_seconds(2, (30, 1)), None);
    near(timing.camera_seconds(3, (30, 1)).unwrap(), 0.0);
    near(timing.camera_seconds(10, (30, 1)).unwrap(), 14.0 / 60.0);
    near(timing.camera_seconds(45, (30, 1)).unwrap(), 2.9);
    near(
        timing.camera_seconds(70, (30, 1)).unwrap(),
        70.0 / 30.0 - 0.1,
    );
    assert_eq!(timing.camera_seconds(90, (30, 1)), None);
    let odd = Timing {
        spans: vec![span(0, 10, 0.0, 1.0)],
        offset: 0.0,
    };
    near(
        odd.camera_seconds(1, (30_000, 1001)).unwrap(),
        (1001.0 / 30_000.0 * 600.0_f64).round() / 600.0,
    );
}

#[test]
fn the_shown_frame_is_the_last_at_or_before_and_the_last_one_holds() {
    let times: Vec<f64> = (0..60).map(|index| f64::from(index) / 30.0).collect();
    assert_eq!(shown(&times, 0.0), 0);
    assert_eq!(shown(&times, 1.0 / 30.0 - 1e-3), 0);
    assert_eq!(shown(&times, 1.0 / 30.0), 1);
    assert_eq!(shown(&times, 42.0 / 30.0 - 1e-9), 42);
    assert_eq!(shown(&times, 1.99), 59);
    assert_eq!(shown(&times, 2.0), 59);
    assert_eq!(shown(&times, 600.0), 59);
}

#[test]
fn fullscreen_fades_outside_the_range_on_a_smoothstep() {
    let entry = Fullscreen {
        start: 30.0,
        end: 60.0,
        ease_in: 7.5,
        ease_out: 7.5,
        window: None,
    };
    assert_eq!(entry.strength(22.0), 0.0);
    assert_eq!(entry.strength(22.5), 0.0);
    near(entry.strength(26.25), 0.5);
    let s: f64 = (29.0 - 22.5) / 7.5;
    near(entry.strength(29.0), s * s * (3.0 - 2.0 * s));
    assert_eq!(entry.strength(30.0), 1.0);
    assert_eq!(entry.strength(60.0), 1.0);
    near(entry.strength(61.0), entry.strength(29.0));
    assert_eq!(entry.strength(67.5), 0.0);
    let sudden = Fullscreen {
        ease_in: 0.0,
        ease_out: 0.0,
        ..entry
    };
    assert_eq!(sudden.strength(29.999), 0.0);
    assert_eq!(sudden.strength(30.0), 1.0);
    assert_eq!(sudden.strength(60.0), 1.0);
    assert_eq!(sudden.strength(60.001), 0.0);
    let cut = Fullscreen {
        window: Some((25.0, 61.0)),
        ..entry
    };
    assert_eq!(cut.strength(24.0), 0.0);
    near(cut.strength(26.25), 0.5);
    assert_eq!(cut.strength(61.0), 0.0);
    let later = Fullscreen {
        start: 61.5,
        end: 70.0,
        ..entry
    };
    near(
        fullscreen_amount(&[entry, later], 61.0),
        entry.strength(61.0).max(later.strength(61.0)),
    );
    assert!(later.strength(61.0) > entry.strength(61.0));
    assert_eq!(fullscreen_amount(&[], 40.0), 0.0);
}

fn coverage_sum(mask: FloatRect, radius: f64, canvas: (usize, usize)) -> f64 {
    let mut total = 0.0;
    for y in 0..canvas.1 {
        for x in 0..canvas.0 {
            total += f64::from(coverage(mask, radius, x as f64 + 0.5, y as f64 + 0.5));
        }
    }
    total
}

#[test]
fn mask_coverage_is_symmetric_and_covers_the_shape_area() {
    let shapes = [
        (rect(10.6, 8.25, 61.7, 40.1), 0.0),
        (rect(10.6, 8.25, 61.7, 40.1), 9.3),
        (rect(20.3, 7.7, 40.1, 40.1), 20.05),
    ];
    for (mask, radius) in shapes {
        let area = mask.width * mask.height - (4.0 - std::f64::consts::PI) * radius * radius;
        let total = coverage_sum(mask, radius, (96, 64));
        assert!(
            (total - area).abs() < area * 2e-3,
            "{total} against {area} for {mask:?} r {radius}"
        );
        let (cx, cy) = (mask.x + mask.width / 2.0, mask.y + mask.height / 2.0);
        for (dx, dy) in [(3.3, 1.1), (30.4, 0.2), (12.0, 19.9), (29.9, 19.6)] {
            let probe = |x: f64, y: f64| coverage(mask, radius, x, y);
            let base = probe(cx + dx, cy + dy);
            assert!((probe(cx - dx, cy + dy) - base).abs() < 1e-5);
            assert!((probe(cx + dx, cy - dy) - base).abs() < 1e-5);
            assert!((probe(cx - dx, cy - dy) - base).abs() < 1e-5);
        }
    }
    let edge = rect(10.6, 0.0, 20.0, 64.0);
    assert!((coverage(edge, 0.0, 10.5, 30.5) - 0.4).abs() < 1e-6);
    assert!((coverage(edge, 0.0, 30.5, 30.5) - 0.6).abs() < 1e-6);
    assert_eq!(coverage(edge, 0.0, 9.5, 30.5), 0.0);
    assert_eq!(coverage(edge, 0.0, 20.5, 30.5), 1.0);
}

fn same_mask((got, got_radius): (FloatRect, f64), (want, want_radius): (FloatRect, f64)) {
    for (a, b) in [
        (got.x, want.x),
        (got.y, want.y),
        (got.width, want.width),
        (got.height, want.height),
        (got_radius, want_radius),
    ] {
        assert!(
            (a - b).abs() < 1e-9,
            "{got:?} r {got_radius} != {want:?} r {want_radius}"
        );
    }
}

#[test]
fn masks_cut_the_centre_of_the_rect() {
    let pip = Pip {
        rect: rect(457.6, 228.0, 160.0, 120.0),
        shape: Shape::Circle,
        radius: 30.0,
        mirror: false,
        shadow: 0.0,
    };
    let centre = rect(477.6, 228.0, 120.0, 120.0);
    same_mask(pip.mask(), (centre, 60.0));
    let with = |shape: Shape| Pip { shape, ..pip }.mask();
    same_mask(with(Shape::Square), (centre, 0.0));
    same_mask(with(Shape::Rounded), (pip.rect, 36.0));
    same_mask(with(Shape::Rectangle), (pip.rect, 0.0));
}

#[test]
fn the_studio_rect_matches_the_golden_projects() {
    let canvas = (640.0, 360.0);
    let camera = (320.0, 240.0);
    let close = |got: FloatRect, want: FloatRect| {
        for (a, b) in [
            (got.x, want.x),
            (got.y, want.y),
            (got.width, want.width),
            (got.height, want.height),
        ] {
            assert!((a - b).abs() < 1e-9, "{got:?} != {want:?}");
        }
    };
    close(
        studio_rect(canvas, camera, 25.0, (0.84, 0.8), 2.0),
        rect(457.6, 228.0, 160.0, 120.0),
    );
    close(
        studio_rect(canvas, camera, 40.0, (0.2, 0.25), 2.0),
        rect(7.2, 7.2, 256.0, 192.0),
    );
    close(
        studio_rect(canvas, camera, 25.0, (0.84, 0.8), 5.0),
        rect(457.6, 222.0, 160.0, 120.0),
    );
    close(
        studio_rect(canvas, (1080.0, 1920.0), 50.0, (0.5, 0.5), 0.0),
        rect(218.75, 0.0, 202.5, 360.0),
    );
}

#[test]
fn a_reactive_camera_shrinks_by_the_root_of_the_zoom() {
    let shrink = Shrink {
        center: (537.6, 288.0),
        width: 160.0,
        margin: 7.2,
        aspect: 4.0 / 3.0,
    };
    let canvas = (640.0, 360.0);
    let full = shrink.rect(canvas, 1.0);
    let studio = studio_rect(canvas, (320.0, 240.0), 25.0, (0.84, 0.8), 2.0);
    near(full.x, studio.x);
    near(full.y, studio.y);
    near(full.width, studio.width);
    near(full.height, studio.height);
    let small = shrink.rect(canvas, 1.8);
    near(small.width, 160.0 / 1.8_f64.sqrt());
    near(small.height, small.width * 0.75);
    near(small.x + small.width / 2.0, 537.6);
    near(small.y + small.height / 2.0, 288.0);
    let tall = Shrink {
        width: 2000.0,
        ..shrink
    };
    near(tall.rect(canvas, 4.0).height, 345.6);
    let corner = Shrink {
        center: (700.0, 400.0),
        ..shrink
    }
    .rect(canvas, 4.0);
    near(corner.x + corner.width, 632.8);
    near(corner.y + corner.height, 352.8);
}

#[test]
fn the_shadow_is_a_blurred_mask_moved_down() {
    let pip = Pip {
        rect: rect(20.0, 10.0, 40.0, 30.0),
        shape: Shape::Rectangle,
        radius: 0.0,
        mirror: false,
        shadow: 40.0,
    };
    let shade = shadow_mask((140, 100), &pip);
    let at = |x: i64, y: i64| {
        let column = (x - shade.origin.0) as usize;
        let row = (y - shade.origin.1) as usize;
        shade.coverage[row * shade.size.0 + column]
    };
    assert!((at(40, 26) - 1.0).abs() < 0.05, "{}", at(40, 26));
    assert!((at(30, 26) - at(49, 26)).abs() < 1e-4);
    assert!(at(40, 41) > at(40, 9), "{} {}", at(40, 41), at(40, 9));
    let total: f32 = shade.coverage.iter().sum();
    assert!((f64::from(total) - 1200.0).abs() < 1.0, "{total}");
    assert_eq!(shade.coverage.first().copied(), Some(0.0));
}

fn texture(width: usize, height: usize) -> Texture {
    let bytes: Vec<u8> = (0..width * height)
        .flat_map(|index| {
            let (x, y) = (index % width, index / width);
            [(x * 40 % 256) as u8, (y * 50 % 256) as u8, 200, 255]
        })
        .collect();
    Texture::from_rgba8_premultiplied(width, height, &bytes, Encoding::Output).unwrap()
}

fn touched(before: &LinearCanvas, after: &LinearCanvas) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for y in 0..before.height {
        for x in 0..before.width {
            if before.pixel(x, y) != after.pixel(x, y) {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn every_drawn_pixel_lies_inside_the_bounds() {
    let canvas = (96, 64);
    let picture = texture(16, 12);
    let rects = [
        rect(10.6, 8.25, 40.0, 30.0),
        rect(-6.3, 40.5, 30.2, 22.65),
        rect(70.1, -3.9, 30.0, 22.5),
    ];
    for frame in rects {
        for shape in [
            Shape::Rectangle,
            Shape::Rounded,
            Shape::Circle,
            Shape::Square,
        ] {
            for mirror in [false, true] {
                for shadow in [0.0, 60.0] {
                    let pip = Pip {
                        rect: frame,
                        shape,
                        radius: 30.0,
                        mirror,
                        shadow,
                    };
                    let shade = (shadow > 0.0).then(|| shadow_mask(canvas, &pip));
                    let blank = LinearCanvas::filled(canvas.0, canvas.1, Output::Rec709, [0.5; 3]);
                    let mut drawn = blank.clone();
                    paint_pip(&mut drawn, &picture, &pip, shade.as_ref());
                    let marks = touched(&blank, &drawn);
                    assert_ne!(marks.len(), 0);
                    let bounds = pip_region(canvas, &pip, shade.as_ref()).unwrap();
                    for (x, y) in marks {
                        assert!(
                            (bounds.x..bounds.x + bounds.width).contains(&x)
                                && (bounds.y..bounds.y + bounds.height).contains(&y),
                            "({x}, {y}) outside {bounds:?} for {pip:?}"
                        );
                        let alpha = drawn.pixel(x, y)[3];
                        assert!(alpha > 0.0 && alpha < 1.0 + 1e-4, "{alpha}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_partly_covered_camera_edge_darkens_like_studio() {
    let white = Texture::from_rgba8_premultiplied(4, 4, &[255; 64], Encoding::Output).unwrap();
    let pip = Pip {
        rect: rect(10.6, 2.0, 4.0, 4.0),
        shape: Shape::Rectangle,
        radius: 0.0,
        mirror: false,
        shadow: 0.0,
    };
    let mut canvas = LinearCanvas::filled(20, 8, Output::Rec709, [1.0; 3]);
    paint_pip(&mut canvas, &white, &pip, None);
    let gamma = 1.960_937_5_f32;
    let mixed = 0.4f32.powf(gamma) * 0.4 + 0.6;
    let alpha = 0.4f32 * 0.4 + 0.6;
    let edge = canvas.pixel(10, 3);
    assert!((edge[0] - mixed).abs() < 1e-4, "{edge:?} {mixed}");
    assert!((edge[3] - alpha).abs() < 1e-4, "{edge:?} {alpha}");
    let want = alpha * (mixed / alpha).powf(1.0 / gamma) * 255.0;
    let shown = canvas.to_rgb8().unwrap();
    assert!(
        (f32::from(shown.get_pixel(10, 3).0[0]) - want).abs() <= 0.5 + 1e-3,
        "{:?} {want}",
        shown.get_pixel(10, 3)
    );
    assert!(shown.get_pixel(10, 3).0[0] < 200);
    assert_eq!(shown.get_pixel(12, 3).0, [255; 3]);
    assert_eq!(canvas.pixel(9, 3), [1.0; 4]);
}

#[test]
fn a_camera_below_the_switch_is_drawn_from_its_half_size_copy() {
    let stripes: Vec<u8> = (0..16)
        .flat_map(|_| {
            (0..16).flat_map(|x| {
                [if x % 2 == 0 { 0 } else { 255 }; 3]
                    .into_iter()
                    .chain([255])
            })
        })
        .collect();
    let picture = Texture::from_rgba8_premultiplied(16, 16, &stripes, Encoding::Output).unwrap();
    let centre = |side: f64| {
        let pip = Pip {
            rect: rect(4.0, 4.0, side, side),
            shape: Shape::Rectangle,
            radius: 0.0,
            mirror: false,
            shadow: 0.0,
        };
        let mut canvas = LinearCanvas::filled(20, 20, Output::Rec709, [0.0; 3]);
        paint_pip(&mut canvas, &picture, &pip, None);
        (6..8).map(|x| canvas.pixel(x, 7)[0]).collect::<Vec<_>>()
    };
    let grey = Output::Rec709.to_linear(0.5);
    for value in centre(6.0) {
        assert!((value - grey).abs() < 1e-3, "{value} {grey}");
    }
    let above = centre(7.0);
    assert!(
        above.iter().any(|value| (value - grey).abs() > 0.05),
        "{above:?}"
    );
}

#[test]
fn fullscreen_fills_and_crops_the_canvas_and_fades() {
    let picture = texture(16, 12);
    let blank = LinearCanvas::filled(32, 18, Output::Rec709, [0.5; 3]);
    let mut none = blank.clone();
    paint_fullscreen(&mut none, &picture, false, 0.0);
    assert_eq!(touched(&blank, &none), []);
    let mut full = blank.clone();
    paint_fullscreen(&mut full, &picture, false, 1.0);
    assert_eq!(touched(&blank, &full).len(), 32 * 18);
    let mut mirrored = blank.clone();
    paint_fullscreen(&mut mirrored, &picture, true, 1.0);
    for y in 0..18 {
        for x in 0..32 {
            let (a, b) = (full.pixel(x, y), mirrored.pixel(31 - x, y));
            assert!((a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5);
        }
    }
    let mut half = blank.clone();
    paint_fullscreen(&mut half, &picture, false, 0.5);
    let (under, over, mixed) = (blank.pixel(16, 9), full.pixel(16, 9), half.pixel(16, 9));
    assert!((mixed[1] - f32::midpoint(under[1], over[1])).abs() < 1e-5);
}

fn run(name: &str, args: Value) -> crate::output::Output {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
}

fn colours(dir: &Path) -> PathBuf {
    let stills: Vec<PathBuf> = [[230, 20, 20], [20, 230, 20], [20, 20, 230]]
        .iter()
        .enumerate()
        .map(|(index, colour)| {
            let path = dir.join(format!("still-{index}.png"));
            image::RgbImage::from_pixel(64, 64, image::Rgb(*colour))
                .save(&path)
                .unwrap();
            path
        })
        .collect();
    let camera = dir.join("camera.mp4");
    run(
        "images-to-video",
        json!({ "input": stills, "seconds": 1, "crossfade": 0, "width": 64, "height": 64, "fps": 10, "output": camera }),
    );
    camera
}

fn scene(camera: PathBuf) -> Scene {
    Scene {
        width: 64,
        height: 48,
        rate: (10, 1),
        videos: vec![
            ("screen".to_owned(), PathBuf::from("screen.mov")),
            ("camera".to_owned(), camera),
        ],
        clips: vec![SceneClip {
            source: "screen".to_owned(),
            start: 0,
            end: 70,
            from: 0.0,
            speed: 1.0,
            crop: FloatRect::WHOLE,
            layer: 0,
            drawn: rect(0.0, 0.0, 64.0, 48.0),
        }],
    }
}

#[test]
fn plans_are_validated() {
    let scene = scene(PathBuf::from("missing-camera.mp4"));
    let feed = json!({"source": "camera", "follows": "screen", "rect": {"x": 1, "y": 1, "width": 8, "height": 6}});
    let message = |plan: Value| match layers(&plan, &scene, None) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    assert!(message(json!({"feeds": []})).contains("at least one"));
    assert!(message(json!({"feeds": [feed], "size": 1})).contains("size"));
    assert!(message(json!({"feeds": [feed], "layout": "side"})).contains("side"));
    assert!(message(json!({"feeds": [feed], "mask": {"shape": "star"}})).contains("star"));
    assert!(
        message(json!({"feeds": [feed], "mask": {"shape": "rounded", "radius": 51}}))
            .contains("radius")
    );
    assert!(message(json!({"feeds": [feed], "shadow": 101})).contains("shadow"));
    assert!(
        message(json!({"feeds": [{"source": "cam", "follows": "screen", "rect": {"x": 1, "y": 1, "width": 8, "height": 6}}]}))
            .contains("`cam`")
    );
    assert!(
        message(json!({"feeds": [{"source": "camera", "follows": "camera"}]})).contains("follows")
    );
    assert!(
        message(json!({"feeds": [{"source": "camera", "follows": "screen"}]})).contains("`rect`")
    );
    assert!(
        message(json!({"feeds": [{"source": "camera", "follows": "screen", "rect": {"x": 1, "y": 1, "width": 0, "height": 6}}]}))
            .contains("above 0")
    );
    assert!(message(json!({"feeds": [feed, feed]})).contains("another feed"));
    assert!(
        message(json!({"feeds": [feed], "fullscreen": [{"start": 5, "end": 5}]}))
            .contains("after `start`")
    );
    assert!(
        message(json!({"feeds": [feed], "fullscreen": [{"start": 5, "end": 9, "ease_in": -1}]}))
            .contains("ease_in")
    );
    assert!(
        message(json!({"feeds": [feed], "fullscreen": [{"start": 5, "end": 9, "window": {"start": 3, "end": 2}}]}))
            .contains("window")
    );
    assert!(message(json!({"feeds": [feed]})).contains("cannot read the camera video"));
    let shrinking = |width: f64, margin: f64| {
        let mut feed = feed.clone();
        feed["shrink_on_zoom"] =
            json!({"center": {"x": 5, "y": 4}, "width": width, "margin": margin});
        message(json!({"feeds": [feed]}))
    };
    assert!(shrinking(8.0, 1.0).contains("cannot read the camera video"));
    assert!(shrinking(0.0, 1.0).contains("`width` above 0"));
    assert!(shrinking(8.0, -1.0).contains("`margin` of 0 or more"));
    assert!(shrinking(8.0, 24.0).contains("no room"));
    let hidden = layers(
        &json!({"feeds": [{"source": "camera", "follows": "screen"}], "layout": "none"}),
        &scene,
        None,
    )
    .unwrap();
    assert!(hidden.is_empty());
}

fn dominant(canvas: &LinearCanvas, x: u32, y: u32) -> usize {
    let image = canvas.to_rgb8().unwrap();
    let pixel = image.get_pixel(x, y).0;
    (0..3).max_by_key(|channel| pixel[*channel]).unwrap()
}

#[test]
fn camera_frames_follow_the_screen_hold_at_the_end_and_fill_the_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let scene = scene(colours(dir.path()));
    let plan = json!({
        "feeds": [{"source": "camera", "follows": "screen", "offset": 0.5, "rect": {"x": 16.5, "y": 12.25, "width": 32, "height": 24}}],
        "mask": {"shape": "rounded"},
        "fullscreen": [{"start": 60, "end": 62, "ease_in": 0, "ease_out": 0}]
    });
    let drawn = layers(&plan, &scene, None).unwrap();
    assert_eq!(drawn.len(), 2);
    let (pip, fullscreen) = (&drawn[0], &drawn[1]);
    let blank = LinearCanvas::filled(64, 48, Output::Rec709, [0.5; 3]);
    let frame = |frame: u64| FrameTime {
        frame,
        seconds: frame as f64 / 10.0,
    };
    assert!(!pip.active(frame(4)));
    assert!(pip.active(frame(5)));
    assert!(!fullscreen.active(frame(5)));
    assert!(fullscreen.active(frame(61)));
    assert!(!pip.active(frame(70)));
    let mut early = blank.clone();
    pip.draw(frame(4), &mut early).unwrap();
    assert_eq!(touched(&blank, &early), []);
    for (at, colour) in [
        (5, 0),
        (14, 0),
        (15, 1),
        (24, 1),
        (25, 2),
        (34, 2),
        (55, 2),
        (20, 1),
    ] {
        let mut canvas = blank.clone();
        pip.draw(frame(at), &mut canvas).unwrap();
        assert_eq!(dominant(&canvas, 32, 24), colour, "frame {at}");
        assert_eq!(canvas.pixel(2, 2), blank.pixel(2, 2));
    }
    let mut canvas = blank.clone();
    for layer in &drawn {
        layer.draw(frame(61), &mut canvas).unwrap();
    }
    assert_eq!(dominant(&canvas, 1, 1), 2);
    assert_eq!(dominant(&canvas, 62, 46), 2);
}
