use std::sync::Arc;

use serde_json::{Value, json};

use super::clip_effects::Effects;
use super::timeline::{Layer, Rect, Scaling};
use super::zoom::{Framing, Lens, LensClip, State, Zoom, ZoomSpec, milliseconds, sample, zooms};

const RATE: (u32, u32) = (30, 1);

fn specs(value: Value) -> Vec<ZoomSpec> {
    serde_json::from_value(value).unwrap()
}

fn resolved(value: Value) -> Vec<Zoom> {
    zooms(&specs(value), RATE, 90).unwrap()
}

fn close(found: State, scale: f64, x: f64, y: f64) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(
        near(found.scale, scale) && near(found.x, x) && near(found.y, y),
        "{found:?} is not ({scale}, {x}, {y})"
    );
}

fn smooth(fraction: f64) -> f64 {
    fraction * fraction * (3.0 - 2.0 * fraction)
}

#[test]
fn zooms_are_checked_and_sorted_by_start() {
    let error = |value: Value| zooms(&specs(value), RATE, 90).unwrap_err().to_string();
    assert!(
        error(json!([{ "start": 20, "end": 10, "scale": 2.0 }])).contains("`start` must be before")
    );
    assert!(
        error(json!([{ "start": 20, "end": 91, "scale": 2.0 }])).contains("past the end of the 90")
    );
    assert!(error(json!([{ "start": 0, "end": 9, "scale": 17.0 }])).contains("`scale` must be"));
    assert!(
        error(json!([{ "start": 0, "end": 9, "scale": 2.0, "focus": { "x": 0.5, "y": -0.1 } }]))
            .contains("`focus.x` and `focus.y`")
    );
    let list = resolved(json!([
        { "start": 40, "end": 60, "scale": 2.0 },
        { "start": 0, "end": 20, "scale": 1.5, "focus": { "x": 0.1, "y": 0.9 }, "follow_cursor": true }
    ]));
    assert_eq!(
        list.iter().map(|zoom| zoom.start).collect::<Vec<_>>(),
        [0, 40]
    );
    assert_eq!(list[0].focus, (0.1, 0.9));
    assert!(list[0].follow_cursor);
    assert_eq!(list[1].focus, (0.5, 0.5));
    assert!((list[1].end_ms - 2000.0).abs() < 1e-9);
}

#[test]
fn a_lone_zoom_eases_in_and_out_around_its_edges() {
    let list = resolved(
        json!([{ "start": 15, "end": 75, "scale": 1.5, "focus": { "x": 0.2, "y": 0.8 } }]),
    );
    close(sample(0.0, &list, None), 1.0, 0.5, 0.5);
    close(sample(250.0, &list, None), 1.0, 0.5, 0.5);
    close(sample(500.0, &list, None), 1.25, 0.35, 0.65);
    let weight = smooth((600.0 - 250.0) / 500.0);
    close(
        sample(600.0, &list, None),
        1.0 + 0.5 * weight,
        0.5 - 0.3 * weight,
        0.5 + 0.3 * weight,
    );
    close(sample(750.0, &list, None), 1.5, 0.2, 0.8);
    close(sample(1500.0, &list, None), 1.5, 0.2, 0.8);
    close(sample(2500.0, &list, None), 1.25, 0.35, 0.65);
    close(sample(2750.0, &list, None), 1.0, 0.5, 0.5);
    close(sample(2800.0, &list, None), 1.0, 0.5, 0.5);
}

#[test]
fn a_short_zoom_ramps_over_a_quarter_of_its_length() {
    let list = resolved(json!([{ "start": 30, "end": 42, "scale": 2.0 }]));
    close(sample(900.0, &list, None), 1.0, 0.5, 0.5);
    close(sample(1000.0, &list, None), 1.5, 0.5, 0.5);
    close(sample(1100.0, &list, None), 2.0, 0.5, 0.5);
    close(sample(1300.0, &list, None), 2.0, 0.5, 0.5);
    close(sample(1500.0, &list, None), 1.0, 0.5, 0.5);
}

#[test]
fn connected_zooms_glide_from_one_to_the_next() {
    let list = resolved(json!([
        { "start": 9, "end": 39, "scale": 1.8, "focus": { "x": 0.3, "y": 0.3 } },
        { "start": 42, "end": 78, "scale": 2.2, "focus": { "x": 0.7, "y": 0.7 } }
    ]));
    close(sample(1000.0, &list, None), 1.8, 0.3, 0.3);
    close(sample(1050.0, &list, None), 1.8, 0.3, 0.3);
    let weight = smooth((1350.0 - 1050.0) / 600.0);
    close(
        sample(1350.0, &list, None),
        1.8 + 0.4 * weight,
        0.3 + 0.4 * weight,
        0.3 + 0.4 * weight,
    );
    close(sample(1650.0, &list, None), 2.2, 0.7, 0.7);
    close(sample(2000.0, &list, None), 2.2, 0.7, 0.7);
}

#[test]
fn zooms_far_apart_return_to_the_whole_picture_between() {
    let list = resolved(json!([
        { "start": 0, "end": 30, "scale": 2.0 },
        { "start": 60, "end": 90, "scale": 3.0 }
    ]));
    close(sample(1500.0, &list, None), 1.0, 0.5, 0.5);
    close(sample(2500.0, &list, None), 3.0, 0.5, 0.5);
}

#[test]
fn a_zoom_that_follows_the_cursor_falls_back_to_its_focus() {
    let list = resolved(json!([
        { "start": 15, "end": 75, "scale": 1.8, "focus": { "x": 0.4, "y": 0.6 }, "follow_cursor": true }
    ]));
    close(sample(1000.0, &list, Some((0.9, 0.1))), 1.8, 0.9, 0.1);
    close(sample(1000.0, &list, None), 1.8, 0.4, 0.6);
    let still = resolved(json!([{ "start": 15, "end": 75, "scale": 1.8 }]));
    close(sample(1000.0, &still, Some((0.9, 0.1))), 1.8, 0.5, 0.5);
}

#[test]
fn milliseconds_count_output_frames() {
    assert!((milliseconds((30, 1), 15) - 500.0).abs() < 1e-9);
    assert!((milliseconds((30_000, 1001), 30) - 1001.0).abs() < 1e-9);
}

fn mapped(framing: Framing, state: State, point: (f32, f32)) -> (f32, f32) {
    framing.through(state).apply(point.0, point.1)
}

fn near(found: (f32, f32), wanted: (f32, f32)) {
    assert!(
        (found.0 - wanted.0).abs() < 1e-3 && (found.1 - wanted.1).abs() < 1e-3,
        "{found:?} is not {wanted:?}"
    );
}

#[test]
fn the_whole_picture_maps_onto_its_fitted_rectangle() {
    let framing = Framing::new((640, 360), (64.0, 36.0, 512.0, 288.0), Scaling::Fit);
    near(mapped(framing, State::IDENTITY, (64.0, 36.0)), (0.0, 0.0));
    near(
        mapped(framing, State::IDENTITY, (576.0, 324.0)),
        (640.0, 360.0),
    );
    let letterboxed = Framing::new((640, 360), (0.0, 0.0, 640.0, 640.0), Scaling::Fit);
    near(
        mapped(letterboxed, State::IDENTITY, (0.0, 140.0)),
        (0.0, 0.0),
    );
    let stretched = Framing::new((640, 360), (0.0, 0.0, 320.0, 360.0), Scaling::Stretch);
    near(
        mapped(stretched, State::IDENTITY, (160.0, 180.0)),
        (320.0, 180.0),
    );
    let filled = Framing::new((640, 360), (0.0, 0.0, 360.0, 360.0), Scaling::Fill);
    near(mapped(filled, State::IDENTITY, (0.0, 0.0)), (140.0, 0.0));
    near(
        mapped(filled, State::IDENTITY, (360.0, 360.0)),
        (500.0, 360.0),
    );
}

#[test]
fn a_zoomed_focus_lands_on_the_centre_of_the_fitted_rectangle() {
    let framing = Framing::new((640, 360), (64.0, 36.0, 512.0, 288.0), Scaling::Fit);
    let state = State {
        scale: 1.5,
        x: 0.25,
        y: 0.75,
    };
    near(mapped(framing, state, (320.0, 180.0)), (160.0, 270.0));
    let step = mapped(framing, state, (321.2, 180.0)).0 - mapped(framing, state, (320.0, 180.0)).0;
    assert!((step - 1.0).abs() < 1e-3, "{step}");
}

fn lens(rect: Rect, effects: Option<Effects>) -> Lens {
    let layer = Layer {
        source: 0,
        start: 0,
        end: 90,
        from: 0.0,
        clock: 0.0,
        speed: 1.0,
        fit: Scaling::Fit,
        rect,
        opacity: 1.0,
        fade_in: 0,
        fade_out: 0,
        effects,
    };
    Lens {
        zooms: resolved(json!([
            { "start": 15, "end": 75, "scale": 1.5, "focus": { "x": 0.25, "y": 0.75 } }
        ])),
        rate: RATE,
        canvas: (640, 360),
        clips: vec![LensClip {
            layer,
            picture: Some((640, 360)),
            cursor: Arc::new(Vec::new()),
        }],
    }
}

#[test]
fn the_cursor_lens_moves_points_with_the_zoom() {
    let padded = Rect {
        x: 64,
        y: 36,
        width: 512,
        height: 288,
    };
    let lens = lens(padded, None);
    assert!(lens.placing(0, 0).is_none());
    let (to_canvas, scale) = lens.placing(0, 45).unwrap();
    assert!((scale - 1.5).abs() < 1e-9);
    near(to_canvas.apply(0.25, 0.75), (320.0, 180.0));
    near(to_canvas.apply(0.5, 0.75), (512.0, 180.0));
    let view = lens.picture_view(0, 45, (640, 360)).unwrap();
    near(view.apply(512.0, 180.0), (320.0, 270.0));
}

#[test]
fn clips_with_effects_zoom_through_their_own_placement() {
    let whole = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 360,
    };
    let plain = lens(whole, None);
    let effected = lens(whole, Some(Effects::default()));
    assert!(effected.picture_view(0, 45, (640, 360)).is_none());
    let (idle, scale) = effected.placing(0, 0).unwrap();
    near(idle.apply(0.25, 0.75), (160.0, 270.0));
    assert!((scale - 1.0).abs() < 1e-9);
    let (with_effects, _) = effected.placing(0, 45).unwrap();
    let (without, _) = plain.placing(0, 45).unwrap();
    for point in [(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)] {
        near(
            with_effects.apply(point.0, point.1),
            without.apply(point.0, point.1),
        );
    }
}
