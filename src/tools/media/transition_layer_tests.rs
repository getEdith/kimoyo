use serde_json::{Value, json};

use super::super::linear::Output;
use super::*;

const RATE: (u32, u32) = (30, 1);
const LENGTH: u64 = 60;
const SIZE: (usize, usize) = (64, 36);

fn parsed(plan: &Value) -> Result<Vec<Edge>> {
    let specs: Vec<TransitionSpec> = serde_json::from_value(plan.clone())?;
    edges(&specs, RATE, LENGTH)
}

fn time(frame: u64) -> FrameTime {
    FrameTime {
        frame,
        seconds: seconds((30, 1), frame),
    }
}

fn built(plan: &Value) -> Box<dyn Layer> {
    layer(&parsed(plan).unwrap(), SIZE).unwrap()
}

fn error(plan: &Value) -> String {
    parsed(plan).unwrap_err().to_string()
}

fn grey(level: f32) -> LinearCanvas {
    LinearCanvas::filled(64, 36, Output::Rec709, [level; 3]).with_threads(1)
}

fn ramp() -> LinearCanvas {
    let mut canvas = grey(0.0);
    canvas.rows(0..36, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let value = ((x * 7 + y * 3) % 64) as f32 / 63.0;
            *pixel = [value, value * 0.5, 1.0 - value, 1.0];
        }
    });
    canvas
}

#[test]
fn an_empty_list_draws_nothing() {
    assert!(layer(&parsed(&json!([])).unwrap(), SIZE).is_none());
}

#[test]
fn every_kind_parses() {
    for kind in ["fade", "flash", "blur", "zoom"] {
        built(&json!([{ "at": 30, "kind": kind, "duration": 0.6 }]));
    }
}

#[test]
fn bad_transitions_are_refused() {
    assert!(error(&json!([{ "at": 30, "kind": "wipe", "duration": 0.6 }])).contains("wipe"));
    assert!(
        error(&json!([{ "at": 30, "kind": "fade", "duration": 0.6, "ease": 1 }])).contains("ease")
    );
    assert!(error(&json!([{ "at": 30, "kind": "fade" }])).contains("duration"));
    for duration in [0.0, -1.0, 4000.0] {
        assert!(
            error(&json!([{ "at": 30, "kind": "fade", "duration": duration }]))
                .contains("transition 0: `duration`")
        );
    }
    assert!(
        error(&json!([{ "at": 60, "kind": "fade", "duration": 0.6 }]))
            .contains("past the end of the 60 frame timeline")
    );
    assert!(
        error(&json!([
            { "at": 30, "kind": "fade", "duration": 0.6 },
            { "at": 30, "kind": "zoom", "duration": 0.4 }
        ]))
        .contains("frame 30")
    );
}

#[test]
fn the_window_is_open_at_both_ends() {
    let transitions = built(&json!([{ "at": 30, "kind": "fade", "duration": 0.6 }]));
    for frame in [0, 21, 39, 59] {
        assert!(!transitions.active(time(frame)), "frame {frame}");
    }
    for frame in 22..=38 {
        assert!(transitions.active(time(frame)), "frame {frame}");
    }
}

#[test]
fn intensity_peaks_at_the_cut_and_falls_off_linearly() {
    let edge = Edge {
        at: 30,
        cut: 1.0,
        half: 0.3,
        kind: Kind::Fade,
    };
    assert_eq!(edge.intensity(1.0), Some(1.0));
    let quarter = edge.intensity(1.075).unwrap();
    assert!((quarter - 0.75).abs() < 1e-12);
    assert!((edge.intensity(0.85).unwrap() - 0.5).abs() < 1e-12);
    assert_eq!(edge.intensity(0.6), None);
    assert_eq!(edge.intensity(1.4), None);
}

#[test]
fn the_earliest_window_wins_where_two_overlap() {
    let transitions = TransitionLayer {
        size: SIZE,
        edges: vec![
            Edge {
                at: 30,
                cut: 1.0,
                half: 0.5,
                kind: Kind::Zoom,
            },
            Edge {
                at: 40,
                cut: 40.0 / 30.0,
                half: 0.5,
                kind: Kind::Flash,
            },
        ],
    };
    let (edge, _) = transitions.find(time(35)).unwrap();
    assert_eq!(edge.kind, Kind::Zoom);
    let (edge, _) = transitions.find(time(46)).unwrap();
    assert_eq!(edge.kind, Kind::Flash);
}

#[test]
fn easing_is_smoothstep() {
    assert_eq!(eased(0.0), 0.0);
    assert_eq!(eased(1.0), 1.0);
    assert_eq!(eased(0.5), 0.5);
    assert!((eased(0.25) - 0.156_25).abs() < 1e-12);
    assert_eq!(eased(-1.0), 0.0);
    assert_eq!(eased(2.0), 1.0);
}

#[test]
fn fade_dissolves_to_black_in_linear_light() {
    let mut canvas = grey(0.8);
    let before = canvas.pixel(3, 3);
    apply(&mut canvas, Kind::Fade, 0.25).unwrap();
    let after = canvas.pixel(3, 3);
    for channel in 0..3 {
        assert!((after[channel] - before[channel] * 0.75).abs() < 1e-6);
    }
    assert_eq!(after[3], 1.0);
    apply(&mut canvas, Kind::Fade, 1.0).unwrap();
    assert_eq!(canvas.pixel(10, 10), [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn flash_dissolves_to_white() {
    let mut canvas = grey(0.2);
    let before = canvas.pixel(0, 0)[0];
    apply(&mut canvas, Kind::Flash, 0.5).unwrap();
    assert!((canvas.pixel(0, 0)[0] - (before * 0.5 + 0.5)).abs() < 1e-6);
    apply(&mut canvas, Kind::Flash, 1.0).unwrap();
    assert_eq!(canvas.pixel(5, 5), [1.0; 4]);
}

#[test]
fn the_blur_kernel_is_normalised_and_symmetric() {
    for radius in [0.4, 1.0, 9.3, 16.0] {
        let kernel = blur_kernel(radius);
        let total: f32 = kernel.iter().sum();
        assert!((total - 1.0).abs() < 1e-5, "radius {radius}");
        assert_eq!(kernel.len() % 2, 1);
        for (low, high) in kernel.iter().zip(kernel.iter().rev()) {
            assert!((low - high).abs() < 1e-7);
        }
    }
}

const FLAT_SLACK: f32 = if cfg!(target_os = "macos") {
    2e-3
} else {
    1e-5
};

#[test]
fn blur_keeps_a_flat_frame_flat() {
    let mut canvas = grey(0.6);
    let before = canvas.pixel(0, 0);
    blur(&mut canvas, 16.0).unwrap();
    for (x, y) in [(0, 0), (63, 35), (31, 17), (5, 30)] {
        for (after, was) in canvas.pixel(x, y).iter().zip(before) {
            assert!((after - was).abs() < FLAT_SLACK);
        }
    }
}

#[test]
fn blur_spreads_detail_and_keeps_the_mean() {
    let mut canvas = ramp();
    let mean = |canvas: &LinearCanvas| {
        let mut sum = 0.0f64;
        for y in 0..36 {
            for x in 0..64 {
                sum += f64::from(canvas.pixel(x, y)[0]);
            }
        }
        sum / (64.0 * 36.0)
    };
    let before = mean(&canvas);
    blur(&mut canvas, 2.0).unwrap();
    assert!((mean(&canvas) - before).abs() < 0.02);
    let spread = (0..63)
        .map(|x| (canvas.pixel(x + 1, 18)[0] - canvas.pixel(x, 18)[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(spread < 0.2, "{spread}");
}

#[test]
fn zoom_views_the_canvas_magnified_about_its_centre() {
    let view = zoom_view((64, 36), 2.0);
    assert_eq!(view.apply(32.0, 18.0), (32.0, 18.0));
    assert_eq!(view.apply(0.0, 0.0), (16.0, 9.0));
    assert_eq!(view.apply(64.0, 36.0), (48.0, 27.0));
}

#[test]
fn only_zoom_transitions_change_the_view() {
    let zoom = built(&json!([{ "at": 30, "kind": "zoom", "duration": 0.6 }]));
    assert!(zoom.view(time(10)).is_none());
    assert_eq!(zoom.view(time(30)), Some(zoom_view((64, 36), 1.2)));
    let (left, _) = zoom.view(time(26)).unwrap().apply(0.0, 0.0);
    assert!(left > 0.0 && left < 32.0 * (1.0 - 1.0 / 1.2) + 1e-4);
    for kind in ["fade", "flash", "blur"] {
        let other = built(&json!([{ "at": 30, "kind": kind, "duration": 0.6 }]));
        assert!(other.view(time(30)).is_none(), "{kind}");
    }
}

#[test]
fn zoom_frames_only_dissolve_when_drawn() {
    let transitions = built(&json!([{ "at": 30, "kind": "zoom", "duration": 0.6 }]));
    let mut canvas = ramp();
    let before = canvas.clone();
    transitions.draw(time(30), &mut canvas).unwrap();
    assert_eq!(canvas.pixel(7, 7), [0.0, 0.0, 0.0, 1.0]);
    let mut canvas = before.clone();
    transitions.draw(time(26), &mut canvas).unwrap();
    let keep = 1.0 - (1.0 - (4.0 / 30.0) / 0.3) as f32;
    for channel in 0..3 {
        assert!((canvas.pixel(7, 7)[channel] - before.pixel(7, 7)[channel] * keep).abs() < 1e-5);
    }
}

#[test]
fn nothing_changes_outside_a_window() {
    let transitions = built(&json!([{ "at": 30, "kind": "zoom", "duration": 0.6 }]));
    let mut canvas = ramp();
    let before = canvas.clone();
    transitions.draw(time(10), &mut canvas).unwrap();
    for (x, y) in [(0, 0), (40, 20)] {
        assert_eq!(canvas.pixel(x, y), before.pixel(x, y));
    }
}
