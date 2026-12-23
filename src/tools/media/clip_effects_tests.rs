use super::super::h264::Picture;
use super::*;

fn spec_grade(value: serde_json::Value) -> anyhow::Result<Grade> {
    grade(serde_json::from_value(value).unwrap(), "clip 0")
}

fn message(result: anyhow::Result<impl std::fmt::Debug>) -> String {
    format!("{:#}", result.unwrap_err())
}

#[test]
fn ffmpeg_coefficients_follow_studio_integer_maths() {
    let studio = spec_grade(serde_json::json!({
        "mode": "ffmpeg709", "brightness": 0.1, "contrast": 1.2, "saturation": 1.4
    }))
    .unwrap();
    assert_eq!(studio.coefficients(), [4915.0, 0.0, 5734.0, -52.0]);
    assert_eq!(Grade::default().coefficients(), [4096.0, 0.0, 4096.0, 0.0]);
    let darker = spec_grade(serde_json::json!({
        "mode": "ffmpeg709", "brightness": -0.5, "contrast": 0.5
    }))
    .unwrap();
    assert_eq!(darker.coefficients(), [2048.0, -65.0, 4096.0, 0.0]);
}

#[test]
fn a_neutral_eq_keeps_grey_and_clamps_the_range() {
    let neutral = Grade::default().coefficients();
    for level in [0u8, 16, 128, 200, 255] {
        let value = f32::from(level) / 255.0;
        let out = eq709([value; 3], neutral);
        for channel in out {
            assert!((channel - value).abs() <= 1.5 / 255.0, "{level}: {out:?}");
        }
    }
    assert_eq!(
        eq709([2.0, -1.0, 0.5], neutral),
        eq709([1.0, 0.0, 0.5], neutral)
    );
}

#[test]
fn native_grading_scales_then_saturates_contrasts_and_brightens() {
    let grade = spec_grade(serde_json::json!({
        "exposure": 1, "brightness": 0.05, "contrast": 1.3, "saturation": 1.6
    }))
    .unwrap();
    let native = grade.native().unwrap();
    let [r, g, b] = native.apply([0.1, 0.2, 0.3]);
    let lifted = [0.2f32, 0.4, 0.6];
    let luma = lifted[0] * 0.2125 + lifted[1] * 0.7154 + lifted[2] * 0.0721;
    let expect = lifted.map(|value| (luma + (value - luma) * 1.6 - 0.5) * 1.3 + 0.5 + 0.05);
    for (got, want) in [r, g, b].into_iter().zip(expect) {
        assert!((got - want).abs() < 1e-6, "{got} {want}");
    }
    assert!(Grade::default().native().is_none());
    let ffmpeg = spec_grade(serde_json::json!({"mode": "ffmpeg709", "contrast": 2})).unwrap();
    assert!(ffmpeg.native().is_none());
}

#[test]
fn grades_are_checked() {
    let fails = |value| message(spec_grade(value));
    assert!(fails(serde_json::json!({"exposure": 11})).contains("`grade.exposure`"));
    assert!(fails(serde_json::json!({"contrast": -1})).contains("`grade.contrast`"));
    assert!(fails(serde_json::json!({"domain": "bt709"})).contains("needs mode ffmpeg709"));
    assert!(
        fails(serde_json::json!({"mode": "ffmpeg709", "saturation": 3.5})).contains("at most 3")
    );
    assert!(serde_json::from_value::<GradeSpec>(serde_json::json!({"gamma": 2})).is_err());
}

fn key(time: f64, scale: f64, ease: &str) -> KeyframeSpec {
    serde_json::from_value(serde_json::json!({
        "time": time, "scale": scale, "x": scale - 1.0, "rotation": 10.0 * scale, "ease": ease
    }))
    .unwrap()
}

#[test]
fn keyframes_hold_ease_and_blend_like_studio() {
    let effects = Effects {
        keyframes: keyframes(
            &[
                key(1.0, 1.0, "smooth"),
                key(2.0, 2.0, "linear"),
                key(3.0, 1.0, "linear"),
            ],
            "clip 0",
        )
        .unwrap(),
        ..Effects::default()
    };
    assert_eq!(effects.sample(0.0).scale, 1.0);
    let eased = effects.sample(1.25);
    assert!((eased.scale - (1.0 + 0.156_25)).abs() < 1e-12);
    let straight = effects.sample(2.25);
    assert!((straight.scale - 1.75).abs() < 1e-12);
    assert!((straight.rotation - 17.5).abs() < 1e-12);
    assert_eq!(effects.sample(9.0).scale, 1.0);
    assert_eq!(Effects::default().sample(4.0).scale, 1.0);
}

#[test]
fn keyframes_and_crops_are_checked() {
    let fails = |keys: &[KeyframeSpec]| message(keyframes(keys, "clip 0"));
    assert!(fails(&[key(1.0, 1.0, "linear"), key(1.0, 2.0, "linear")]).contains("must increase"));
    assert!(fails(&[key(-1.0, 1.0, "linear")]).contains("must not be negative"));
    assert!(fails(&[key(0.0, 0.0, "linear")]).contains("more than 0"));
    let crop_of = |x: f64, width: f64| {
        crop(
            serde_json::from_value(
                serde_json::json!({"x": x, "y": 0, "width": width, "height": 1}),
            )
            .unwrap(),
            "clip 0",
        )
    };
    assert!(crop_of(0.25, 0.5).is_ok());
    assert!(message(crop_of(0.75, 0.5)).contains("inside the picture"));
    assert!(message(crop_of(0.0, 0.0)).contains("`crop.width`"));
    let blur = background(
        serde_json::from_value(serde_json::json!({"blur": -1})).unwrap(),
        "clip 0",
    );
    assert!(message(blur).contains("`background.blur`"));
}

#[test]
fn placement_maps_the_source_centre_to_the_moved_rect_centre() {
    let picture = Picture {
        width: 320,
        height: 180,
        y: vec![0; 320 * 180],
        u: vec![128; 160 * 90],
        v: vec![128; 160 * 90],
    };
    let effects = Effects {
        keyframes: vec![Keyframe {
            time: 0.0,
            scale: 1.5,
            x: 0.1,
            y: -0.05,
            rotation: 90.0,
            ease: Ease::Linear,
        }],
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
    let (forward, source) = clip_placement(&picture, &effects, place, (640, 360));
    assert_eq!(source, (0.0, 0.0, 320.0, 180.0));
    let (x, y) = forward.apply(160.0, 90.0);
    assert!(
        (x - 384.0).abs() < 1e-3 && (y - 162.0).abs() < 1e-3,
        "{x} {y}"
    );
    let (x, y) = forward.apply(170.0, 90.0);
    assert!(
        (x - 384.0).abs() < 1e-3 && (y - 132.0).abs() < 1e-3,
        "{x} {y}"
    );
}

#[test]
fn display_p3_keeps_white_and_tags_the_canvas() {
    let mut canvas = LinearCanvas::filled(2, 2, Output::Rec709, [1.0, 0.0, 0.0]);
    canvas.rows(0..1, |_, row| row[0] = [1.0, 1.0, 1.0, 1.0]);
    to_display_p3(&mut canvas);
    assert_eq!(canvas.output, Output::DisplayP3);
    let white = canvas.pixel(0, 0);
    assert!(
        white.iter().all(|value| (value - 1.0).abs() < 1e-6),
        "{white:?}"
    );
    let red = canvas.pixel(1, 1);
    assert!((red[0] - 0.822_462).abs() < 1e-6 && (red[1] - 0.033_194_2).abs() < 1e-6);
}
