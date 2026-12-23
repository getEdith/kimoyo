use std::path::{Path, PathBuf};

use image::{Delay, Frame, Rgba, RgbaImage};
use serde_json::{Map, Value, json};

use super::plan::Plan;
use super::{Prepared, geometry, presets};
use crate::output::Output;
use crate::registry;
use crate::spec::{Invalid, validate};
use crate::tools::fonts;
use crate::tools::image::profile_tests;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn is_invalid(error: &anyhow::Error) -> bool {
    error.downcast_ref::<Invalid>().is_some()
}

fn parse_error(plan: Value) -> String {
    let error = Plan::parse(&plan.to_string()).unwrap_err();
    assert!(is_invalid(&error), "not Invalid: {error:#}");
    error.to_string()
}

fn render(plan: Value, source: RgbaImage) -> RgbaImage {
    let prepared = Prepared::new(Plan::parse(&plan.to_string()).unwrap()).unwrap();
    prepared.render(source, None).unwrap()
}

fn flat(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(color))
}

fn gradient(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 255 / width.max(2)) as u8,
            (y * 255 / height.max(2)) as u8,
            ((x + y) * 3 % 256) as u8,
            255,
        ])
    })
}

fn save(dir: &Path, name: &str, image: &RgbaImage) -> PathBuf {
    let path = dir.join(name);
    image.save(&path).unwrap();
    path
}

#[test]
fn minimal_plan_parses_with_defaults() {
    let plan = Plan::parse(r#"{"version":1}"#).unwrap();
    assert_eq!(plan.turns, 0);
    assert_eq!(plan.preset_strength, 1.0);
    assert!(plan.layers.is_empty());
    assert!(plan.frame.is_none());
}

#[test]
fn plan_rejects_bad_values() {
    assert!(parse_error(json!({"version": 2})).contains("version 2"));
    assert!(parse_error(json!({})).contains("version"));
    assert!(parse_error(json!({"version": 1, "zoom": 2})).contains("`zoom`"));
    assert!(parse_error(json!({"version": 1, "turns": 4})).contains("turns"));
    assert!(parse_error(json!({"version": 1, "turns": 1.5})).contains("turns"));
    assert!(parse_error(json!({"version": 1, "straighten": 46})).contains("straighten"));
    assert!(
        parse_error(json!({"version": 1, "adjust": {"exposure": 1.5}})).contains("adjust.exposure")
    );
    assert!(parse_error(json!({"version": 1, "adjust": {"grain": -0.1}})).contains("adjust.grain"));
    assert!(parse_error(json!({"version": 1, "adjust": {"glow": 0.1}})).contains("glow"));
    assert!(parse_error(json!({"version": 1, "preset": "sunset"})).contains("preset"));
    assert!(parse_error(json!({"version": 1, "preset_strength": 2})).contains("preset_strength"));
    assert!(parse_error(json!({"version": 1, "frame": {"style": "wavy"}})).contains("frame.style"));
    assert!(parse_error(json!({"version": 1, "frame": {"blur": 1}})).contains("`blur`"));
}

#[test]
fn plan_rejects_empty_crop() {
    let message =
        parse_error(json!({"version": 1, "crop": {"x": 0.2, "y": 0.2, "width": 0, "height": 0.5}}));
    assert!(message.contains("crop"), "{message}");
    let message =
        parse_error(json!({"version": 1, "crop": {"x": 1, "y": 0, "width": 0.5, "height": 0.5}}));
    assert!(message.contains("crop"), "{message}");
}

#[test]
fn plan_rejects_bad_layers() {
    assert!(
        parse_error(json!({"version": 1, "layers": [{"kind": "blob"}]})).contains("layers[0].kind")
    );
    assert!(
        parse_error(json!({"version": 1, "layers": [{"kind": "text"}]})).contains("layers[0].text")
    );
    let message = parse_error(
        json!({"version": 1, "layers": [{"kind": "text", "text": "a", "strokes": []}]}),
    );
    assert!(message.contains("`strokes`"), "{message}");
    assert!(
        parse_error(json!({"version": 1, "layers": [{"kind": "shape", "shape": "star"}]}))
            .contains("layers[0].shape")
    );
    assert!(
        parse_error(
            json!({"version": 1, "layers": [{"kind": "text", "text": "a", "color": "nope"}]})
        )
        .contains("layers[0].color")
    );
    assert!(
        parse_error(json!({"version": 1, "layers": [{"kind": "redact", "opacity": 2}]}))
            .contains("layers[0].opacity")
    );
    assert!(
        parse_error(json!({"version": 1, "layers": [{"kind": "drawing"}]})).contains("strokes")
    );
}

#[test]
fn missing_layer_image_and_unknown_font_are_invalid() {
    let plan = Plan::parse(
        &json!({"version": 1, "layers": [{"kind": "image", "path": "/nonexistent/logo.png"}]})
            .to_string(),
    )
    .unwrap();
    let error = Prepared::new(plan).err().unwrap();
    assert!(is_invalid(&error));
    assert!(error.to_string().contains("/nonexistent/logo.png"));
    let plan = Plan::parse(&json!({"version": 1, "layers": [{"kind": "text", "text": "a", "font": "No Such Font Family 42"}]}).to_string()).unwrap();
    let error = Prepared::new(plan).err().unwrap();
    assert!(is_invalid(&error));
    assert!(error.to_string().contains("No Such Font Family 42"));
}

#[test]
fn turns_flips_straighten_and_crop_set_dimensions() {
    let source = gradient(40, 20);
    assert_eq!(
        render(json!({"version": 1, "turns": 1}), source.clone()).dimensions(),
        (20, 40)
    );
    assert_eq!(
        render(json!({"version": 1, "turns": 2}), source.clone()).dimensions(),
        (40, 20)
    );
    let turned = render(json!({"version": 1, "turns": 1}), source.clone());
    assert_eq!(turned.get_pixel(19, 0), source.get_pixel(0, 0));
    let flipped = render(
        json!({"version": 1, "flip_horizontal": true}),
        source.clone(),
    );
    assert_eq!(flipped.get_pixel(0, 5), source.get_pixel(39, 5));
    let scale = geometry::straighten_scale(400.0, 200.0, 10.0);
    let straightened = render(json!({"version": 1, "straighten": 10}), gradient(400, 200));
    assert_eq!(
        straightened.dimensions(),
        (
            (400.0 * scale).round() as u32,
            (200.0 * scale).round() as u32
        )
    );
    let cropped = render(
        json!({"version": 1, "crop": {"x": 0.25, "y": 0.5, "width": 0.5, "height": 0.5}}),
        source.clone(),
    );
    assert_eq!(cropped.dimensions(), (20, 10));
    assert_eq!(cropped.get_pixel(0, 0), source.get_pixel(10, 10));
}

#[test]
fn straighten_shows_no_blank_corners() {
    let out = render(
        json!({"version": 1, "straighten": -30}),
        flat(300, 200, [200, 40, 40, 255]),
    );
    for (x, y) in [
        (0, 0),
        (out.width() - 1, 0),
        (0, out.height() - 1),
        (out.width() - 1, out.height() - 1),
    ] {
        assert_eq!(out.get_pixel(x, y).0, [200, 40, 40, 255]);
    }
}

#[test]
fn frames_have_expected_sizes() {
    let source = flat(200, 100, [10, 20, 30, 255]);
    let solid = render(
        json!({"version": 1, "frame": {"style": "solid", "width": 0.1, "color": "#ff0000"}}),
        source.clone(),
    );
    assert_eq!(solid.dimensions(), (220, 120));
    assert_eq!(solid.get_pixel(0, 0).0, [255, 0, 0, 255]);
    let polaroid = render(
        json!({"version": 1, "frame": {"style": "polaroid", "width": 0.04}}),
        source.clone(),
    );
    assert_eq!(polaroid.dimensions(), (200 + 8, 100 + 4 + 14));
    assert_eq!(polaroid.get_pixel(4, 4).0, [10, 20, 30, 255]);
    let shadow = render(
        json!({"version": 1, "frame": {"style": "shadow", "width": 0.02}}),
        source.clone(),
    );
    assert_eq!(shadow.dimensions(), (210, 110));
    assert_eq!(shadow.get_pixel(0, 0).0[3], 0);
    assert!(shadow.get_pixel(105, 107).0[3] > 0);
    let rounded = render(
        json!({"version": 1, "frame": {"style": "rounded", "width": 0.05, "radius": 0.2}}),
        source,
    );
    assert_eq!(rounded.dimensions(), (210, 110));
    assert_eq!(rounded.get_pixel(0, 0).0[3], 0);
    assert_eq!(rounded.get_pixel(105, 55).0, [10, 20, 30, 255]);
}

#[test]
fn redaction_changes_only_its_rect() {
    let source = gradient(100, 80);
    for style in ["blur", "pixelate", "solid"] {
        let out = render(
            json!({"version": 1, "layers": [{"kind": "redact", "style": style, "frame": {"x": 0.2, "y": 0.25, "width": 0.4, "height": 0.5}}]}),
            source.clone(),
        );
        let mut changed_inside = 0;
        for (x, y, pixel) in out.enumerate_pixels() {
            let inside = (20..60).contains(&x) && (20..60).contains(&y);
            if inside {
                changed_inside += usize::from(pixel != source.get_pixel(x, y));
            } else {
                assert_eq!(pixel, source.get_pixel(x, y), "{style} changed {x},{y}");
            }
        }
        assert!(
            changed_inside > 400,
            "{style} changed only {changed_inside}"
        );
    }
}

#[test]
fn layer_opacity_and_rotation() {
    let source = flat(100, 100, [0, 0, 0, 255]);
    let half = render(
        json!({"version": 1, "layers": [{"kind": "shape", "shape": "rectangle", "fill": "#ffffff", "stroke_color": "#ffffff", "opacity": 0.5, "frame": {"x": 0.1, "y": 0.4, "width": 0.8, "height": 0.2}}]}),
        source.clone(),
    );
    let middle = half.get_pixel(50, 50).0[0];
    assert!((126..=129).contains(&middle), "{middle}");
    assert_eq!(half.get_pixel(50, 10).0[0], 0);
    let turned = render(
        json!({"version": 1, "layers": [{"kind": "shape", "shape": "rectangle", "fill": "#ffffff", "stroke_color": "#ffffff", "rotation": 90, "frame": {"x": 0.1, "y": 0.4, "width": 0.8, "height": 0.2}}]}),
        source,
    );
    assert_eq!(turned.get_pixel(50, 15).0[0], 255);
    assert_eq!(turned.get_pixel(15, 50).0[0], 0);
}

#[test]
fn text_wraps_inside_its_frame() {
    let source = flat(400, 400, [0, 0, 0, 255]);
    let out = render(
        json!({"version": 1, "layers": [{"kind": "text", "text": "one two three four five six seven", "font": "sans", "size": 0.06, "shadow": false, "frame": {"x": 0.25, "y": 0.1, "width": 0.5, "height": 0.8}}]}),
        source,
    );
    let mut rows = Vec::new();
    for (x, y, pixel) in out.enumerate_pixels() {
        if pixel.0[0] > 40 {
            assert!((95..=305).contains(&x), "ink outside the frame at {x},{y}");
            rows.push(y);
        }
    }
    let top = rows.iter().min().copied().unwrap();
    let bottom = rows.iter().max().copied().unwrap();
    assert!(
        bottom - top > 24 * 3,
        "{top}..{bottom} is not several lines"
    );
    let center = f64::from(top + bottom) / 2.0;
    assert!(
        (center - 200.0).abs() < 20.0,
        "block is not centered: {center}"
    );
}

#[test]
fn adjustments_move_pixels_in_the_right_direction() {
    let source = flat(20, 20, [100, 120, 140, 255]);
    let brighter = render(
        json!({"version": 1, "adjust": {"exposure": 0.5}}),
        source.clone(),
    );
    assert!(brighter.get_pixel(10, 10).0[1] > 120);
    let gray = render(
        json!({"version": 1, "adjust": {"saturation": -1}}),
        source.clone(),
    );
    let pixel = gray.get_pixel(10, 10).0;
    assert!(pixel[0].abs_diff(pixel[2]) <= 1, "{pixel:?}");
    let mono = render(json!({"version": 1, "preset": "mono"}), source.clone());
    let pixel = mono.get_pixel(10, 10).0;
    assert!(pixel[0].abs_diff(pixel[2]) <= 1, "{pixel:?}");
    let none = render(
        json!({"version": 1, "preset": "mono", "preset_strength": 0}),
        source.clone(),
    );
    assert_eq!(none.get_pixel(10, 10), source.get_pixel(10, 10));
}

#[test]
fn preset_luts_match_core_image_reference_points() {
    for (preset, input, expected) in presets::REFERENCE {
        let lut = presets::look(*preset).unwrap();
        let got = lut.sample(input.map(|v| v as f32 / 255.0));
        for k in 0..3 {
            let delta = (got[k] * 255.0 - expected[k] as f32).abs();
            assert!(
                delta <= 1.5,
                "{preset:?} {input:?}: {got:?} vs {expected:?}"
            );
        }
    }
}

#[test]
fn bundled_installed_and_file_fonts_resolve() {
    assert_eq!(
        family(&fonts::resolve("sans", false, false).unwrap()),
        "Geist"
    );
    let bold = fonts::resolve("sans", true, false).unwrap();
    assert!(!bold.embolden);
    assert!(fonts::resolve("mono", true, false).unwrap().embolden);
    assert!(fonts::resolve("bold", false, true).unwrap().slant);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Geist-Regular.ttf");
    let from_file = fonts::resolve(&path.display().to_string(), false, true).unwrap();
    assert!(from_file.slant);
    let error = fonts::resolve("Definitely Not A Font 9000", false, false)
        .err()
        .unwrap();
    assert!(is_invalid(&error));
    assert!(error.to_string().contains("Definitely Not A Font 9000"));
    let installed = [
        "Helvetica",
        "Arial",
        "DejaVu Sans",
        "Liberation Sans",
        "Noto Sans",
    ]
    .into_iter()
    .find_map(|name| {
        fonts::resolve(name, true, false)
            .ok()
            .map(|face| (name, face))
    });
    let Some((name, face)) = installed else {
        eprintln!("no common system font is installed; skipping the installed font check");
        return;
    };
    let found = family(&face);
    assert!(
        found
            .to_ascii_lowercase()
            .starts_with(&name.to_ascii_lowercase()),
        "{found} for {name}"
    );
}

fn family(face: &fonts::Face) -> String {
    let names = face.font.names();
    names
        .get(skrifa::raw::types::NameId::FAMILY_NAME)
        .and_then(|entries| entries.iter().next().map(|entry| entry.name().to_string()))
        .unwrap_or_default()
}

#[test]
fn existing_text_tools_take_fonts() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(dir.path(), "in.png", &flat(200, 120, [30, 60, 90, 255]));
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/GeistMono-Regular.ttf");
    let font = font.display().to_string();
    let plain = dir.path().join("plain.png");
    let custom = dir.path().join("custom.png");
    run("add-text", json!({"input": [input.display().to_string()], "text": "Hello", "output": plain.display().to_string()})).unwrap();
    run("add-text", json!({"input": [input.display().to_string()], "text": "Hello", "font": font, "italic": true, "stroke": 2, "output": custom.display().to_string()})).unwrap();
    assert_ne!(
        image::open(&plain).unwrap().to_rgba8(),
        image::open(&custom).unwrap().to_rgba8()
    );
    let marked = dir.path().join("marked.png");
    run("image-watermark", json!({"input": [input.display().to_string()], "text": "Mark", "font": font, "bold": false, "angle": 150, "output": marked.display().to_string()})).unwrap();
    assert_ne!(
        image::open(&marked).unwrap().to_rgba8(),
        image::open(&input).unwrap().to_rgba8()
    );
    let meme = dir.path().join("meme.png");
    run("meme-generator", json!({"input": input.display().to_string(), "top": "top", "font": font, "output": meme.display().to_string()})).unwrap();
    assert_ne!(
        image::open(&meme).unwrap().to_rgba8(),
        image::open(&input).unwrap().to_rgba8()
    );
    let error = run("add-text", json!({"input": [input.display().to_string()], "text": "x", "font": "Missing Font Name 77", "output": dir.path().join("x.png").display().to_string()})).unwrap_err();
    assert!(is_invalid(&error));
}

#[test]
fn image_edit_writes_files_and_reports_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(dir.path(), "photo.png", &gradient(120, 80));
    let target = dir.path().join("out.jpg");
    let output = run("image-edit", json!({"input": input.display().to_string(), "plan": "{\"version\":1,\"turns\":1}", "output": target.display().to_string()})).unwrap();
    assert_eq!(output.data["width"], 80);
    assert_eq!(output.data["height"], 120);
    assert_eq!(output.data["format"], "jpeg");
    let preview = dir.path().join("preview.png");
    let output = run("image-edit", json!({"input": input.display().to_string(), "plan": "{\"version\":1}", "max_size": 60, "output": preview.display().to_string()})).unwrap();
    assert_eq!(output.data["width"], 60);
    assert_eq!(output.data["height"], 40);
    let rounded = run("image-edit", json!({"input": dir.path().join("out.jpg").display().to_string(), "plan": "{\"version\":1,\"frame\":{\"style\":\"rounded\"}}"})).unwrap();
    assert_eq!(rounded.data["format"], "png");
    let error = run("image-edit", json!({"input": input.display().to_string(), "plan": "{\"version\":1,\"crop\":{\"x\":0,\"y\":0,\"width\":0,\"height\":1}}"})).unwrap_err();
    assert!(is_invalid(&error));
}

#[test]
fn image_edit_keeps_animations() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("anim.gif");
    {
        let file = std::fs::File::create(&input).unwrap();
        let mut encoder = image::codecs::gif::GifEncoder::new(file);
        encoder
            .set_repeat(image::codecs::gif::Repeat::Finite(3))
            .unwrap();
        for shade in [40u8, 120, 200] {
            let frame = Frame::from_parts(
                flat(30, 20, [shade, 0, 0, 255]),
                0,
                0,
                Delay::from_numer_denom_ms(70, 1),
            );
            encoder.encode_frame(frame).unwrap();
        }
    }
    let target = dir.path().join("out.gif");
    let output = run("image-edit", json!({"input": input.display().to_string(), "plan": "{\"version\":1,\"turns\":1,\"frame\":{\"style\":\"solid\",\"width\":0.1}}", "output": target.display().to_string()})).unwrap();
    assert_eq!(output.data["frames"], 3);
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
        std::fs::File::open(&target).unwrap(),
    ))
    .unwrap();
    let frames: Vec<Frame> = image::AnimationDecoder::into_frames(decoder)
        .collect_frames()
        .unwrap();
    assert_eq!(frames.len(), 3);
    for frame in &frames {
        assert_eq!(frame.buffer().dimensions(), (24, 34));
        assert_eq!(
            frame.delay().numer_denom_ms().0 / frame.delay().numer_denom_ms().1.max(1),
            70
        );
    }
    let still = dir.path().join("still.jpg");
    let output = run("image-edit", json!({"input": input.display().to_string(), "plan": "{\"version\":1}", "output": still.display().to_string()})).unwrap();
    assert!(output.data.get("warnings").is_some());
}

const STUDIO_OVERSHOOT: [(u32, i32); 2] = [(80, 8), (450, 33)];
const OVERSHOOT_MARGIN: i32 = 2;

#[test]
fn scaled_edges_overshoot_no_more_than_studio() {
    const DARK: u8 = 64;
    const LIGHT: u8 = 192;
    let picture = RgbaImage::from_fn(1200, 800, |x, y| {
        let inside = (300..900).contains(&x) && (200..600).contains(&y);
        let level = if inside { LIGHT } else { DARK };
        Rgba([level, level, level, 255])
    });
    for (longest, studio) in STUDIO_OVERSHOOT {
        let scaled = geometry::fitted(picture.clone(), longest).unwrap();
        assert_eq!(scaled.dimensions(), (longest, longest * 2 / 3));
        let levels = || scaled.pixels().map(|pixel| i32::from(pixel.0[0]));
        let above = levels().max().unwrap() - i32::from(LIGHT);
        let below = i32::from(DARK) - levels().min().unwrap();
        let most = studio + OVERSHOOT_MARGIN;
        assert!(
            above <= most && below <= most,
            "{longest} px: {above} above and {below} below the picture's levels, Studio reaches {studio}"
        );
        assert_eq!(scaled.get_pixel(0, 0), picture.get_pixel(0, 0));
        assert_eq!(
            scaled.get_pixel(longest / 2, longest / 3),
            picture.get_pixel(600, 400)
        );
    }
}

#[test]
fn image_edit_converts_color_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("p3.png");
    std::fs::write(&input, profile_tests::patches("png", true)).unwrap();
    let layered = json!({"version": 1, "layers": [{"kind": "image", "path": input, "frame": {"x": 0, "y": 0, "width": 1, "height": 1}}]});
    let blank = save(dir.path(), "blank.png", &flat(640, 400, [0, 0, 0, 255]));
    for (name, source, plan) in [
        ("source.png", &input, json!({"version": 1})),
        ("layer.png", &blank, layered),
    ] {
        let target = dir.path().join(name);
        run(
            "image-edit",
            json!({"input": source, "plan": plan.to_string(), "output": target}),
        )
        .unwrap();
        let edited = image::open(&target).unwrap().to_rgb8();
        let shown = edited.get_pixel(80, 250).0;
        for (got, want) in shown.into_iter().zip([219u8, 94, 32]) {
            assert!(
                got.abs_diff(want) <= 1,
                "{name}: {shown:?} is not the P3 patch in sRGB"
            );
        }
    }
}

#[test]
fn scaling_keeps_the_color_of_see_through_edges() {
    let color = [100, 60, 180];
    let picture = RgbaImage::from_fn(700, 500, |x, y| {
        let shown = (150..550).contains(&x) && (100..400).contains(&y);
        let [red, green, blue] = color;
        Rgba([red, green, blue, if shown { 255 } else { 0 }])
    });
    let scaled = geometry::fitted(picture, 90).unwrap();
    let mut soft = 0;
    for pixel in scaled.pixels().filter(|pixel| pixel.0[3] >= 32) {
        soft += usize::from(pixel.0[3] < 224);
        for (got, want) in pixel.0.into_iter().zip(color) {
            assert!(
                got.abs_diff(want) <= want / 8 + 2,
                "{pixel:?} is not the color {color:?}"
            );
        }
    }
    assert!(soft > 0, "no pixel is partly see-through");
}
