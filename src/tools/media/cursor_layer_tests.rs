use serde_json::json;

use super::super::linear::{Output, srgb_to_linear};
use super::*;

fn sample(time_ms: f64, x: f64, y: f64) -> Sample {
    Sample {
        time_ms,
        x,
        y,
        visible: true,
        click: false,
    }
}

fn clicked(mut sample: Sample) -> Sample {
    sample.click = true;
    sample
}

fn hidden(mut sample: Sample) -> Sample {
    sample.visible = false;
    sample
}

fn position(found: Lookup) -> (f64, f64) {
    let current = found.current.unwrap();
    (current.x, current.y)
}

fn whole_canvas(width: f64, height: f64) -> Placement {
    Placement {
        layer: 0,
        start: 0,
        end: 100,
        from: 0.0,
        speed: 1.0,
        crop: FloatRect::WHOLE,
        drawn: FloatRect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        },
    }
}

#[test]
fn nothing_shows_before_the_first_sample() {
    let samples = [sample(100.0, 0.5, 0.5)];
    let found = lookup(&samples, 99.0, true);
    assert_eq!(found.current, None);
    assert!(!found.clicked);
}

#[test]
fn without_smoothing_the_pointer_holds_each_sample() {
    let samples = [sample(0.0, 0.0, 0.0), sample(100.0, 1.0, 1.0)];
    assert_eq!(position(lookup(&samples, 0.0, false)), (0.0, 0.0));
    assert_eq!(position(lookup(&samples, 99.0, false)), (0.0, 0.0));
    assert_eq!(position(lookup(&samples, 100.0, false)), (1.0, 1.0));
}

#[test]
fn smoothing_follows_a_smoothstep_between_close_samples() {
    let samples = [sample(0.0, 0.0, 0.2), sample(100.0, 1.0, 0.6)];
    let (x, y) = position(lookup(&samples, 50.0, true));
    assert!((x - 0.5).abs() < 1e-12 && (y - 0.4).abs() < 1e-12);
    let (x, _) = position(lookup(&samples, 25.0, true));
    assert!((x - 0.156_25).abs() < 1e-12);
    let found = lookup(&samples, 25.0, true).current.unwrap();
    assert_eq!(found.time_ms, 0.0);
}

#[test]
fn smoothing_skips_long_gaps_and_hidden_neighbours() {
    let far = [sample(0.0, 0.0, 0.0), sample(151.0, 1.0, 1.0)];
    assert_eq!(position(lookup(&far, 100.0, true)), (0.0, 0.0));
    let edge = [sample(0.0, 0.0, 0.0), sample(150.0, 1.0, 1.0)];
    assert_eq!(position(lookup(&edge, 75.0, true)), (0.5, 0.5));
    let invisible = [sample(0.0, 0.0, 0.0), hidden(sample(50.0, 1.0, 1.0))];
    assert_eq!(position(lookup(&invisible, 25.0, true)), (0.0, 0.0));
}

#[test]
fn the_pointer_goes_stale_after_150_milliseconds() {
    let samples = [sample(0.0, 0.3, 0.3), sample(400.0, 0.6, 0.6)];
    assert!(lookup(&samples, 150.0, false).current.is_some());
    assert!(lookup(&samples, 150.01, false).current.is_none());
    assert!(lookup(&samples, 399.0, true).current.is_none());
    assert!(lookup(&samples, 400.0, true).current.is_some());
}

#[test]
fn a_click_lights_the_halo_for_300_milliseconds() {
    let samples: Vec<Sample> = (0..20)
        .map(|step| {
            let point = sample(f64::from(step) * 50.0, 0.5, 0.5);
            if step == 4 { clicked(point) } else { point }
        })
        .collect();
    assert!(!lookup(&samples, 199.0, false).clicked);
    assert!(lookup(&samples, 200.0, false).clicked);
    assert!(lookup(&samples, 350.0, false).clicked);
    assert!(lookup(&samples, 500.0, false).clicked);
    assert!(!lookup(&samples, 500.01, false).clicked);
}

#[test]
fn click_kinds_and_bad_samples_are_read_like_studio() {
    let document = json!({
        "version": 2,
        "samples": [
            {"timeMs": 200, "cx": 1.5, "cy": -0.25, "interactionType": "double-click"},
            {"timeMs": 100, "cx": 0.1, "cy": 0.2, "visible": false},
            {"timeMs": "300", "cx": 0.1, "cy": 0.2},
            {"cx": 0.1, "cy": 0.2},
            {"timeMs": 50, "cx": 0.4, "cy": 0.6, "interactionType": "move", "visible": "no"}
        ]
    });
    let samples = parse_samples(&document).unwrap();
    assert_eq!(samples.len(), 3);
    assert_eq!(samples[0].time_ms, 50.0);
    assert!(samples[0].visible && !samples[0].click);
    assert!(!samples[1].visible);
    assert_eq!((samples[2].x, samples[2].y), (1.0, 0.0));
    assert!(samples[2].click);
    assert!(parse_samples(&json!({"points": []})).is_none());
}

#[test]
fn positions_map_through_the_crop_and_the_drawn_rect() {
    let placement = Placement {
        crop: FloatRect {
            x: 0.25,
            y: 0.1,
            width: 0.5,
            height: 0.8,
        },
        drawn: FloatRect {
            x: 10.5,
            y: 20.25,
            width: 300.0,
            height: 160.0,
        },
        ..whole_canvas(0.0, 0.0)
    };
    let near = |point: (f64, f64), want: (f64, f64)| {
        let (x, y) = placement.to_canvas(point.0, point.1).unwrap();
        assert!(
            (x - want.0).abs() < 1e-9 && (y - want.1).abs() < 1e-9,
            "{x} {y}"
        );
    };
    near((0.25, 0.1), (10.5, 20.25));
    near((0.5, 0.5), (160.5, 100.25));
    near((0.75, 0.9), (310.5, 180.25));
    near((0.0, 0.0), (-139.5, 0.25));
    assert!(placement.shows(0.25, 0.85));
    assert!(!placement.shows(0.75, 0.5));
    assert!(!placement.shows(0.5, 0.1));
    assert!(placement.shows(0.5, 0.100_001));
    assert!(!placement.shows(0.2, 0.5));
}

#[test]
fn the_topmost_clip_of_the_source_sets_time_and_place() {
    let low = whole_canvas(640.0, 360.0);
    let high = Placement {
        start: 30,
        end: 60,
        from: 2.0,
        speed: 2.0,
        ..whole_canvas(320.0, 180.0)
    };
    let track = Track {
        placements: vec![low, high],
        samples: Vec::new(),
    };
    let (placement, time) = track.at(10, (30, 1)).unwrap();
    assert_eq!(placement.drawn.width, 640.0);
    assert!((time - 333.333_333).abs() < 1e-3);
    let (placement, time) = track.at(45, (30, 1)).unwrap();
    assert_eq!(placement.drawn.width, 320.0);
    assert!((time - 3000.0).abs() < 1e-9);
    assert!(track.at(100, (30, 1)).is_none());
}

#[test]
fn the_sprite_and_halo_scale_with_the_canvas_width() {
    assert_eq!(sprite_scale(1920, 1.0), 0.5);
    assert_eq!(sprite_scale(640, 2.5), 640.0 / 1920.0 * 1.25);
    assert_eq!(halo_radii(1920), (16.0, 48.0));
    assert_eq!(halo_radii(160), (2.0, 8.0));
    assert_eq!(halo_weight(0.0, (16.0, 48.0)), 1.0);
    assert_eq!(halo_weight(32.0, (16.0, 48.0)), 0.5);
    assert_eq!(halo_weight(48.0, (16.0, 48.0)), 0.0);
}

fn scene(dir: &std::path::Path, samples: &Value) -> Scene {
    let video = dir.join("screen.mov");
    std::fs::write(
        dir.join("screen.mov.cursor.json"),
        serde_json::to_vec(samples).unwrap(),
    )
    .unwrap();
    Scene {
        width: 64,
        height: 36,
        rate: (30, 1),
        videos: vec![("screen".to_owned(), video)],
        clips: vec![SceneClip {
            source: "screen".to_owned(),
            start: 0,
            end: 90,
            from: 0.0,
            speed: 1.0,
            crop: FloatRect::WHOLE,
            layer: 0,
            drawn: FloatRect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 36.0,
            },
        }],
    }
}

#[test]
fn plans_are_validated() {
    let dir = tempfile::tempdir().unwrap();
    let scene = scene(dir.path(), &json!({"samples": []}));
    let message = |plan: Value| match layers(&plan, &scene) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    assert!(message(json!({"tracks": []})).contains("at least one"));
    assert!(message(json!({"tracks": [{"source": "screen"}], "scale": 5})).contains("scale"));
    assert!(message(json!({"tracks": [{"source": "cam"}]})).contains("`cam`"));
    assert!(message(json!({"tracks": [{"source": "screen"}], "size": 1})).contains("size"));
    assert!(
        message(json!({"tracks": [{"source": "screen"}, {"source": "screen"}]}))
            .contains("another track")
    );
    assert!(
        message(
            json!({"tracks": [{"source": "screen", "samples_file": dir.path().join("none.json")}]})
        )
        .contains("cannot read")
    );
    let (pointer, halo) = layers(&json!({"tracks": [{"source": "screen"}]}), &scene).unwrap();
    assert!(pointer.is_some() && halo.is_none());
    let (pointer, halo) = layers(
        &json!({"tracks": [{"source": "screen"}], "pointer": false, "highlight": true}),
        &scene,
    )
    .unwrap();
    assert!(pointer.is_none() && halo.is_some());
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
fn the_pointer_tip_lands_on_the_sample_and_hides_outside_the_crop() {
    let dir = tempfile::tempdir().unwrap();
    let scene = scene(
        dir.path(),
        &json!({"samples": [{"timeMs": 0, "cx": 0.25, "cy": 0.5}, {"timeMs": 100, "cx": 0.5, "cy": 0.0}]}),
    );
    let (pointer, _) = layers(
        &json!({"tracks": [{"source": "screen"}], "scale": 4}),
        &scene,
    )
    .unwrap();
    let pointer = pointer.unwrap();
    let blank = LinearCanvas::filled(64, 36, Output::Rec709, [0.5; 3]);
    let mut canvas = blank.clone();
    pointer
        .draw(
            FrameTime {
                frame: 0,
                seconds: 0.0,
            },
            &mut canvas,
        )
        .unwrap();
    let marks = touched(&blank, &canvas);
    let left = marks.iter().map(|(x, _)| *x).min().unwrap();
    let top = marks.iter().map(|(_, y)| *y).min().unwrap();
    assert!(
        (15..=16).contains(&left) && (17..=18).contains(&top),
        "{left} {top}"
    );
    let mut later = blank.clone();
    pointer
        .draw(
            FrameTime {
                frame: 3,
                seconds: 0.1,
            },
            &mut later,
        )
        .unwrap();
    assert_eq!(touched(&blank, &later), []);
}

#[test]
fn the_halo_shows_for_a_hidden_pointer_but_not_a_hidden_sample() {
    let dir = tempfile::tempdir().unwrap();
    let scene = scene(
        dir.path(),
        &json!({"samples": [
            {"timeMs": 0, "cx": 0.5, "cy": 0.0, "interactionType": "click"},
            {"timeMs": 100, "cx": 0.5, "cy": 0.5, "visible": false}
        ]}),
    );
    let (pointer, halo) = layers(
        &json!({"tracks": [{"source": "screen"}], "pointer": false, "highlight": true}),
        &scene,
    )
    .unwrap();
    assert!(pointer.is_none());
    let halo = halo.unwrap();
    let blank = LinearCanvas::filled(64, 36, Output::Rec709, [0.0; 3]);
    let mut canvas = blank.clone();
    halo.draw(
        FrameTime {
            frame: 0,
            seconds: 0.0,
        },
        &mut canvas,
    )
    .unwrap();
    let centre = canvas.pixel(31, 0);
    assert!((centre[3] - 1.0).abs() < 1e-6);
    assert!((centre[0] - 0.8).abs() < 1e-3, "{centre:?}");
    assert_eq!(canvas.pixel(31, 20), blank.pixel(31, 20));
    let mut hidden = blank.clone();
    halo.draw(
        FrameTime {
            frame: 3,
            seconds: 0.1,
        },
        &mut hidden,
    )
    .unwrap();
    assert_eq!(touched(&blank, &hidden), []);
}

#[test]
fn the_sprite_shrinks_by_halves_first_in_srgb_then_in_linear_light() {
    let canvas = LinearCanvas::filled(1, 1, Output::Rec709, [0.0; 3]);
    let levels = sprite_levels(&|texel| canvas.linearize(texel, Encoding::Srgb));
    let sizes: Vec<(usize, usize)> = levels
        .iter()
        .map(|level| (level.width, level.height))
        .collect();
    assert_eq!(
        sizes,
        [
            (64, 96),
            (32, 48),
            (16, 24),
            (8, 12),
            (4, 6),
            (2, 3),
            (1, 2)
        ]
    );
    let encoded = |x: usize, y: usize| -> [f32; 4] {
        let at = (y * 64 + x) * 4;
        [0, 1, 2, 3].map(|channel| f32::from(SPRITE[at + channel]) / 255.0)
    };
    let (x, y) = (2, 20);
    let mut mean = [0.0f32; 4];
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        for (sum, value) in mean.iter_mut().zip(encoded(2 * x + dx, 2 * y + dy)) {
            *sum += value / 4.0;
        }
    }
    assert!(mean[3] > 0.0 && mean[3] < 1.0, "{mean:?}");
    let texel = levels[1].texel(x as i64, y as i64);
    let expected = srgb_to_linear(mean[0] / mean[3]) * mean[3];
    assert!((texel[0] - expected).abs() < 1e-4, "{texel:?} {expected}");
    assert!((texel[3] - mean[3]).abs() < 1e-6);
    let parent = |px: i64, py: i64| levels[1].texel(px, py);
    let averaged: f32 = [(6, 40), (7, 40), (6, 41), (7, 41)]
        .iter()
        .map(|&(px, py)| parent(px, py)[0] / 4.0)
        .sum();
    assert!((levels[2].texel(3, 20)[0] - averaged).abs() < 1e-6);
}

#[test]
fn the_sprite_level_switches_where_core_image_does() {
    assert_eq!(sprite_level(1.0), 0);
    assert_eq!(sprite_level(0.6), 0);
    assert_eq!(sprite_level(0.436), 0);
    assert_eq!(sprite_level(0.435), 1);
    assert_eq!(sprite_level(0.7 / 3.0), 1);
    assert_eq!(sprite_level(0.218), 1);
    assert_eq!(sprite_level(0.217), 2);
    assert_eq!(sprite_level(0.4167), 1);
    assert_eq!(sprite_level(1.0 / 6.0), 2);
    assert_eq!(sprite_level(0.01), 6);
}

#[test]
fn layers_say_when_they_draw() {
    let dir = tempfile::tempdir().unwrap();
    let samples: Vec<Value> = (0..20)
        .map(|step| {
            json!({
                "timeMs": step * 50,
                "cx": 0.5,
                "cy": 0.5,
                "visible": !(8..12).contains(&step),
                "interactionType": if step == 2 { "click" } else { "move" }
            })
        })
        .chain([json!({"timeMs": 2000, "cx": 0.5, "cy": 0.5, "interactionType": "click"})])
        .collect();
    let scene = scene(dir.path(), &json!({ "samples": samples }));
    let (pointer, halo) = layers(
        &json!({"tracks": [{"source": "screen"}], "highlight": true}),
        &scene,
    )
    .unwrap();
    let (pointer, halo) = (pointer.unwrap(), halo.unwrap());
    let states = |frame: u64| {
        let time = FrameTime {
            frame,
            seconds: frame as f64 / 30.0,
        };
        (pointer.active(time), halo.active(time))
    };
    assert_eq!(states(0), (true, false));
    assert_eq!(states(3), (true, true));
    assert_eq!(states(9), (true, true));
    assert_eq!(states(12), (false, false));
    assert_eq!(states(13), (false, false));
    assert_eq!(states(18), (true, false));
    assert_eq!(states(30), (true, false));
    assert_eq!(states(36), (false, false));
    assert_eq!(states(60), (true, true));
    assert_eq!(states(63), (true, true));
    assert_eq!(states(66), (false, false));
}

#[test]
fn every_drawn_pixel_lies_inside_the_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let points = [
        (0.5, 0.5),
        (0.0, 0.01),
        (0.999, 0.999),
        (0.31, 0.77),
        (0.02, 0.98),
    ];
    let samples: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(index, (cx, cy))| {
            json!({"timeMs": index * 200, "cx": cx, "cy": cy, "interactionType": "click"})
        })
        .collect();
    let scene = scene(dir.path(), &json!({ "samples": samples }));
    for scale in [0.5, 1.0, 2.5, 4.0] {
        for smooth in [false, true] {
            let (pointer, halo) = layers(
                &json!({"tracks": [{"source": "screen"}], "scale": scale, "smooth": smooth, "highlight": true}),
                &scene,
            )
            .unwrap();
            for layer in [pointer.unwrap(), halo.unwrap()] {
                for frame in [0, 2, 6, 12, 18, 24, 27] {
                    let time = FrameTime {
                        frame,
                        seconds: frame as f64 / 30.0,
                    };
                    let blank = LinearCanvas::filled(64, 36, Output::Rec709, [0.5; 3]);
                    let mut canvas = blank.clone();
                    layer.draw(time, &mut canvas).unwrap();
                    let marks = touched(&blank, &canvas);
                    if marks.is_empty() {
                        continue;
                    }
                    assert!(layer.active(time), "frame {frame} drew while inactive");
                    let bounds = layer.bounds(time).unwrap();
                    for (x, y) in marks {
                        assert!(
                            (bounds.x..bounds.x + bounds.width).contains(&x)
                                && (bounds.y..bounds.y + bounds.height).contains(&y),
                            "({x}, {y}) outside {bounds:?} at frame {frame}, scale {scale}"
                        );
                    }
                }
            }
        }
    }
}

fn zoom_lens() -> Arc<Lens> {
    use super::super::clip_effects::Effects;
    use super::super::timeline::{Layer as Clip, Rect, Scaling};
    use super::super::zoom::{LensClip, ZoomSpec, zooms};
    let specs: Vec<ZoomSpec> = serde_json::from_value(json!([
        { "start": 15, "end": 75, "scale": 1.5, "focus": { "x": 0.25, "y": 0.75 } }
    ]))
    .unwrap();
    let layer = Clip {
        source: 0,
        start: 0,
        end: 90,
        from: 0.0,
        clock: 0.0,
        speed: 1.0,
        fit: Scaling::Fit,
        rect: Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 360,
        },
        opacity: 1.0,
        fade_in: 0,
        fade_out: 0,
        effects: None::<Effects>,
    };
    Arc::new(Lens {
        zooms: zooms(&specs, (30, 1), 90).unwrap(),
        rate: (30, 1),
        canvas: (640, 360),
        clips: vec![LensClip {
            layer,
            picture: Some((640, 360)),
            cursor: Arc::new(Vec::new()),
        }],
    })
}

#[test]
fn the_pointer_and_halo_follow_a_zoom_and_only_the_pointer_grows() {
    let cursor = Cursor {
        width: 640,
        height: 360,
        rate: (30, 1),
        scale: 1.0,
        smooth: false,
        tracks: vec![Track {
            placements: vec![whole_canvas(640.0, 360.0)],
            samples: vec![sample(0.0, 0.5, 0.75), clicked(sample(1450.0, 0.5, 0.75))],
        }],
        lens: Some(zoom_lens()),
    };
    let at = |frame: u64| cursor.pointers(frame).next().unwrap();
    let (x, y, zoom) = at(0);
    assert!((x - 320.0).abs() < 1e-3 && (y - 270.0).abs() < 1e-3 && zoom == 1.0);
    let (x, y, zoom) = at(44);
    assert!(
        (x - 560.0).abs() < 1e-3 && (y - 180.0).abs() < 1e-3,
        "{x} {y}"
    );
    assert!((zoom - 1.5).abs() < 1e-9);
    let (x, y) = cursor.halos(44).next().unwrap();
    assert!(
        (x - 560.0).abs() < 1e-3 && (y - 180.0).abs() < 1e-3,
        "{x} {y}"
    );
}
