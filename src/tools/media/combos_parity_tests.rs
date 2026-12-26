use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Value, json};

use super::camera_layer::studio_rect;
use super::clip_effects::{self, GradeSpec, eq709};
use super::linear::{Affine, LinearCanvas, Output, linear_to_video_gamma, video_gamma_to_linear};
use super::parity_support::{goldens, rendered};
use super::text_parity_tests::{
    FROZEN_COMBOS, ZOOMED, annotations, same_text_rendering_as_goldens, shown, with, zoomed_plan,
};
use super::timeline::{Composite, Media, Plan, Surface, composite};

const LENGTH: u64 = 90;
const CANVAS: (f64, f64) = (640.0, 360.0);
const CAMERA: (f64, f64) = (320.0, 240.0);
const CENTER: (f64, f64) = (0.84, 0.8);

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/combos")
}

fn zoom(scale: f64, focus: Option<(f64, f64)>) -> Value {
    let mut zoom = json!({"start": 15, "end": 75, "scale": scale});
    match focus {
        Some((x, y)) => zoom["focus"] = json!({"x": x, "y": y}),
        None => zoom["follow_cursor"] = json!(true),
    }
    json!([zoom])
}

fn pointer() -> Value {
    json!({"tracks": [{"source": "screen"}], "highlight": true})
}

fn camera(shrinks: bool) -> Value {
    let rect = studio_rect(CANVAS, CAMERA, 25.0, CENTER, 2.0);
    let mut feed = json!({
        "source": "camera",
        "follows": "screen",
        "offset": 0.1,
        "rect": {"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height}
    });
    if shrinks {
        feed["shrink_on_zoom"] = json!({
            "center": {"x": CANVAS.0 * CENTER.0, "y": CANVAS.1 * CENTER.1},
            "width": CANVAS.0 * 0.25,
            "margin": CANVAS.1 * 0.02
        });
    }
    json!({
        "feeds": [feed],
        "mask": {"shape": "rounded", "radius": 30},
        "mirror": true,
        "shadow": 40
    })
}

fn native() -> Value {
    json!({"exposure": 0.5, "brightness": 0.05, "contrast": 1.3, "saturation": 1.6})
}

fn equalizer() -> Value {
    json!({"mode": "ffmpeg709", "domain": "bt709", "brightness": 0.1, "contrast": 1.2, "saturation": 1.4})
}

fn motion() -> Value {
    json!([
        {"time": 0, "scale": 1},
        {"time": 1.5, "scale": 1.3, "x": 0.1, "y": -0.05, "rotation": 15, "ease": "smooth"},
        {"time": 3, "scale": 0.9}
    ])
}

fn base(root: &Path) -> Value {
    json!({
        "version": 2,
        "canvas": {
            "width": 640,
            "height": 360,
            "fps": {"num": 30, "den": 1},
            "frames": LENGTH,
            "background": "#171b25"
        },
        "sources": [
            {"id": "screen", "path": root.join("screen.mov"), "kind": "video"},
            {"id": "camera", "path": root.join("camera.mov"), "kind": "video"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": LENGTH, "mute": true}]
    })
}

fn plan(root: &Path, name: &str) -> Value {
    if name.starts_with(ZOOMED) {
        return zoomed_plan(root, name);
    }
    if name == "everything" {
        return everything(root);
    }
    let mut plan = base(root);
    let manual = zoom(1.8, Some((0.3, 0.4)));
    match name {
        "cursor-zoom-manual" => {
            plan["zooms"] = manual;
            plan["cursor"] = pointer();
        }
        "cursor-zoom-follow" | "cursor-zoom-follow-smooth" => {
            plan["zooms"] = zoom(1.8, None);
            plan["cursor"] = pointer();
            if name.ends_with("smooth") {
                plan["cursor"]["scale"] = json!(2.5);
                plan["cursor"]["smooth"] = json!(true);
            }
        }
        "camera-zoom" | "camera-zoom-reactive" | "camera-fullscreen-zoom" => {
            plan["zooms"] = manual;
            plan["camera"] = camera(name.ends_with("reactive"));
            if name == "camera-fullscreen-zoom" {
                plan["camera"]["fullscreen"] = json!([{"start": 30, "end": 60}]);
            }
        }
        "zoom-crop-keyframes-grade" | "zoom-crop-keyframes-grade-follow" => {
            plan["clips"][0]["crop"] = json!({"x": 0.2, "y": 0.1, "width": 0.6, "height": 0.7});
            plan["clips"][0]["keyframes"] = motion();
            plan["clips"][0]["grade"] = native();
            plan["zooms"] = manual;
            if name.ends_with("follow") {
                plan["zooms"] = zoom(1.5, None);
                plan["cursor"] = pointer();
            }
        }
        "zoom-ffmpeg709" => {
            plan["clips"][0]["grade"] = equalizer();
            plan["zooms"] = manual;
            plan["cursor"] = pointer();
        }
        "cursor-rounded-backdrop" | "zoom-rounded-backdrop" => {
            plan["canvas"]["background"] = json!("#3A7BD5");
            plan["backdrop"] = json!({"padding": 10, "radius": 12, "shadow": 40});
            plan["cursor"] = pointer();
            if name.starts_with("zoom") {
                plan["zooms"] = zoom(1.5, Some((0.1, 0.2)));
            }
        }
        "grade-fractional-backdrop"
        | "ffmpeg709-fractional-backdrop"
        | "grade-fractional-rounded" => {
            plan["canvas"]["background"] = json!("#3A7BD5");
            plan["backdrop"] = json!({"padding": 7});
            plan["clips"][0]["grade"] = if name.starts_with("grade") {
                native()
            } else {
                equalizer()
            };
            if name.ends_with("rounded") {
                plan["backdrop"] = json!({"padding": 7, "radius": 12, "shadow": 40});
            }
        }
        other => panic!("no plan for the golden case {other}"),
    }
    plan
}

fn everything(root: &Path) -> Value {
    let mut plan = base(root);
    let sources = plan["sources"].as_array_mut().unwrap();
    for (id, file) in [("wallpaper", "wallpaper.png"), ("overlay", "overlay.png")] {
        sources.push(json!({"id": id, "path": root.join(file), "kind": "image"}));
    }
    plan["clips"] = json!([
        {
            "source": "screen", "start": 0, "end": 45, "in": 0, "mute": true,
            "crop": {"x": 0.1, "y": 0.1, "width": 0.8, "height": 0.8},
            "keyframes": motion(),
            "grade": native()
        },
        {
            "source": "screen", "start": 45, "end": LENGTH, "in": 1.5, "mute": true,
            "grade": equalizer()
        }
    ]);
    plan["transitions"] = json!([{"at": 45, "kind": "zoom", "duration": 0.6}]);
    plan["backdrop"] = json!({
        "padding": 7, "radius": 12, "shadow": 40, "wallpaper": "wallpaper", "blur": 20
    });
    plan["cursor"] = pointer();
    plan["camera"] = camera(false);
    plan["camera"]["mask"] = json!({"shape": "circle"});
    plan["camera"]["mirror"] = json!(false);
    plan["camera"]["fullscreen"] =
        json!([{"start": 69, "end": 81, "window": {"start": 45, "end": LENGTH}}]);
    plan["zooms"] = zoom(1.5, None);
    let boxed = |x: f64, y: f64| shown(24, 67, (x, y), (25.0, 16.0));
    let caption = annotations("caption-styled")[0]["text"].clone();
    plan["annotations"] = json!([
        with(
            boxed(25.0, 30.0),
            "blur",
            json!({"mode": "gaussian", "amount": 12})
        ),
        with(
            boxed(60.0, 30.0),
            "blur",
            json!({"mode": "mosaic", "amount": 16})
        ),
        with(boxed(30.0, 60.0), "arrow", json!({"color": "#34B27B"})),
        with(boxed(60.0, 60.0), "image", json!({"source": "overlay"})),
        with(shown(24, 67, (50.0, 80.0), (60.0, 12.0)), "text", caption)
    ]);
    plan
}

fn text_differs(name: &str) -> bool {
    let drawn_text = [
        "everything",
        "transition-zoom-caption",
        "transition-zoom-text",
    ];
    drawn_text.contains(&name) && !same_text_rendering_as_goldens()
}

const NEAR: f32 = 0.001;
const TIES: usize = 4;
const EDGE_NEAR: f32 = 0.02;
const EDGE_TIES: usize = 12;
const LEAN: usize = 8;
const ZOOM_RAMP: u64 = 8;
const NEEDS_CORE_IMAGE: (&str, u64) = ("everything", 89);

fn drawn(plan: &Value, frame: u64) -> LinearCanvas {
    let timeline = Plan::parse(plan).and_then(Plan::resolve).unwrap();
    let media = Media::open(&timeline, Some(&[frame])).unwrap();
    let mut canvas = None;
    composite(
        &timeline,
        &media,
        &[frame],
        false,
        Surface::Rgb,
        &mut |_, made| {
            canvas = Some(match made {
                Composite::Linear(made) => made,
                Composite::Picture(made) => {
                    LinearCanvas::from_picture(&made.into_8bit(), Output::Rec709)
                }
            });
            Ok(())
        },
    )
    .unwrap();
    canvas.unwrap()
}

fn without_overlays(plan: &Value) -> Value {
    let mut plan = plan.clone();
    for layer in ["cursor", "camera", "annotations"] {
        plan.as_object_mut().unwrap().remove(layer);
    }
    plan
}

fn shown_clip(plan: &Value, frame: u64) -> usize {
    plan["clips"]
        .as_array()
        .unwrap()
        .iter()
        .position(|clip| {
            clip["start"].as_u64().unwrap() <= frame && frame < clip["end"].as_u64().unwrap()
        })
        .unwrap()
}

fn ungraded(plan: &Value, clip: usize) -> Value {
    let mut plan = plan.clone();
    plan["clips"][clip]["grade"] = json!({});
    plan
}

fn hidden_clip(plan: &Value) -> Value {
    let mut plan = plan.clone();
    for clip in plan["clips"].as_array_mut().unwrap() {
        clip["opacity"] = json!(0);
    }
    plan
}

fn without_shadow(plan: &Value) -> Value {
    let mut plan = plan.clone();
    if let Some(backdrop) = plan.get_mut("backdrop") {
        backdrop["shadow"] = json!(0);
    }
    plan
}

fn coefficients(plan: &Value, clip: usize) -> [f32; 4] {
    let spec: GradeSpec = serde_json::from_value(plan["clips"][clip]["grade"].clone()).unwrap();
    clip_effects::grade(spec, "clip").unwrap().coefficients()
}

struct Rounding {
    raw: LinearCanvas,
    graded: LinearCanvas,
    layered_raw: LinearCanvas,
    layered: LinearCanvas,
    clip: LinearCanvas,
    bare: LinearCanvas,
    coefficients: [f32; 4],
    padded: Option<f64>,
    frame: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Lean {
    higher: usize,
    lower: usize,
}

impl Lean {
    const fn include(&mut self, other: Self) {
        self.higher += other.higher;
        self.lower += other.lower;
    }

    fn one_sided(self) -> bool {
        self.higher + self.lower >= LEAN && self.higher.min(self.lower) == 0
    }
}

fn zooming(plan: &Value, frame: u64) -> bool {
    plan["zooms"].as_array().is_some_and(|zooms| {
        zooms.iter().any(|zoom| {
            let (start, end) = (zoom["start"].as_u64(), zoom["end"].as_u64());
            start.unwrap() <= frame + ZOOM_RAMP && frame < end.unwrap() + ZOOM_RAMP
        })
    })
}

fn padded_scale(plan: &Value, clip: usize, frame: u64) -> Option<f64> {
    let moved = &plan["clips"][clip];
    if zooming(plan, frame) || !moved["keyframes"].is_null() || !moved["crop"].is_null() {
        return None;
    }
    Some(1.0 - plan["backdrop"]["padding"].as_f64()? / 50.0)
}

fn picture_coverage(scale: f64, x: usize, y: usize) -> f64 {
    let covered = |pixel: usize, side: f64| {
        let position = (pixel as f64 + 0.5 - side * (1.0 - scale) / 2.0) / scale;
        (0.5 + position.min(side - position)).clamp(0.0, 1.0)
    };
    covered(x, CANVAS.0) * covered(y, CANVAS.1)
}

fn steps() -> impl Iterator<Item = [i32; 3]> {
    (0..27)
        .map(|mix| [mix % 3 - 1, mix / 3 % 3 - 1, mix / 9 - 1])
        .filter(|steps| *steps != [0; 3])
}

fn code(linear: f32, alpha: f32) -> f32 {
    let alpha = alpha.max(f32::EPSILON);
    let shown = linear_to_video_gamma(linear / alpha).clamp(0.0, 1.0) * alpha;
    (shown * 255.0 + 0.5).floor()
}

impl Rounding {
    fn new(plan: &Value, frame: u64) -> Self {
        let clip = shown_clip(plan, frame);
        let clips = without_overlays(plan);
        let raw = ungraded(&clips, clip);
        let layered = drawn(plan, frame);
        let seen = without_shadow(&raw);
        Self {
            graded: drawn(&clips, frame),
            layered_raw: drawn(&ungraded(plan, clip), frame),
            clip: drawn(&seen, frame),
            bare: drawn(&hidden_clip(&seen), frame),
            raw: drawn(&raw, frame),
            layered,
            coefficients: coefficients(plan, clip),
            padded: padded_scale(plan, clip, frame),
            frame,
        }
    }

    fn fades(&self, x: usize, y: usize) -> bool {
        self.padded.is_some_and(|scale| {
            let covered = picture_coverage(scale, x, y);
            covered > 0.0 && covered < 1.0
        })
    }

    fn kept(&self, x: usize, y: usize) -> f32 {
        let (graded, layered) = (self.graded.pixel(x, y), self.layered.pixel(x, y));
        if graded == layered {
            return 1.0;
        }
        let (raw, layered_raw) = (self.raw.pixel(x, y), self.layered_raw.pixel(x, y));
        let channel = (0..3)
            .max_by(|&left, &right| {
                let change = |channel: usize| (graded[channel] - raw[channel]).abs();
                change(left).total_cmp(&change(right))
            })
            .unwrap();
        let change = graded[channel] - raw[channel];
        if change.abs() < 1e-3 {
            return 0.0;
        }
        ((layered[channel] - layered_raw[channel]) / change).clamp(0.0, 1.0)
    }

    fn source(&self, x: usize, y: usize) -> [f32; 3] {
        let raw = self.raw.pixel(x, y);
        let alpha = raw[3].max(f32::EPSILON);
        [0, 1, 2].map(|channel| linear_to_video_gamma(raw[channel] / alpha).clamp(0.0, 1.0) * 255.0)
    }

    fn lands(&self, (x, y): (usize, usize), codes: [f32; 3], golden: [u8; 3]) -> bool {
        let (graded, layered) = (self.graded.pixel(x, y), self.layered.pixel(x, y));
        let kept = self.kept(x, y);
        let slack = if kept < 1.0 { 1.0 } else { 0.0 };
        let moved =
            eq709(codes.map(|code| code / 255.0), self.coefficients).map(video_gamma_to_linear);
        let alpha = graded[3];
        (0..3).all(|channel| {
            let shown = layered[channel] + kept * (moved[channel] * alpha - graded[channel]);
            (code(shown, layered[3]) - f32::from(golden[channel])).abs() <= slack
        })
    }

    fn rounds(&self, x: usize, y: usize, golden: [u8; 3], near: f32) -> Option<f32> {
        let value = self.source(x, y).map(|code| code + 0.5);
        let distance = |channel: usize, step: i32| {
            let part = value[channel].fract();
            match step {
                0 => 0.0,
                1 => 1.0 - part,
                _ => part,
            }
        };
        steps()
            .map(|steps| {
                let furthest = (0..3)
                    .map(|channel| distance(channel, steps[channel]))
                    .fold(0.0, f32::max);
                (steps, furthest)
            })
            .filter(|(steps, furthest)| {
                let codes = [0, 1, 2].map(|channel| value[channel].floor() + steps[channel] as f32);
                *furthest <= near && self.lands((x, y), codes, golden)
            })
            .map(|(_, furthest)| furthest)
            .min_by(f32::total_cmp)
    }

    fn judge(&self, ours: &RgbImage, golden: &RgbImage) -> Result<Lean, String> {
        let (mut ties, mut edge_ties) = (0, 0);
        let (mut furthest, mut furthest_edge) = (0.0f32, 0.0f32);
        let mut lean = Lean::default();
        let mut wrong = Vec::new();
        for (column, row, want) in golden.enumerate_pixels() {
            let got = ours.get_pixel(column, row);
            let (x, y) = (column as usize, row as usize);
            let fades = self.fades(x, y);
            if fades {
                for channel in 0..3 {
                    lean.higher += usize::from(got.0[channel] > want.0[channel]);
                    lean.lower += usize::from(got.0[channel] < want.0[channel]);
                }
            }
            if (0..3).all(|channel| got.0[channel].abs_diff(want.0[channel]) <= 2) {
                continue;
            }
            let inside = self.clip.pixel(x, y) != self.bare.pixel(x, y);
            let near = if fades { EDGE_NEAR } else { NEAR };
            let explained = inside.then(|| self.rounds(x, y, want.0, near)).flatten();
            match explained {
                None => wrong.push(format!(
                    "({x}, {y}) ours {:?} golden {:?} source {:?}",
                    got.0,
                    want.0,
                    self.source(x, y)
                )),
                Some(distance) if fades => {
                    edge_ties += 1;
                    furthest_edge = furthest_edge.max(distance);
                }
                Some(distance) => {
                    ties += 1;
                    furthest = furthest.max(distance);
                }
            }
        }
        println!(
            "  frame {}: ties {ties} up to {furthest:.5}, edge ties {edge_ties} up to {furthest_edge:.5}, edge values {} higher {} lower, wrong {}",
            self.frame,
            lean.higher,
            lean.lower,
            wrong.len()
        );
        if wrong.is_empty() && ties <= TIES && edge_ties <= EDGE_TIES {
            return Ok(lean);
        }
        let first = &wrong[..wrong.len().min(3)];
        Err(format!(
            "{ties} rounding ties, {edge_ties} on edges, {} wrong pixels {first:?}",
            wrong.len()
        ))
    }
}

fn worst(ours: &RgbImage, golden: &RgbImage) -> u8 {
    ours.iter()
        .zip(golden.iter())
        .map(|(ours, golden)| ours.abs_diff(*golden))
        .max()
        .unwrap_or(0)
}

fn matches_studio(
    name: &str,
    plan: &Value,
    frame: u64,
    ours: &RgbImage,
    golden: &RgbImage,
) -> Result<Lean, String> {
    let worst = worst(ours, golden);
    if worst <= 2 || text_differs(name) {
        return Ok(Lean::default());
    }
    if plan["clips"][shown_clip(plan, frame)]["grade"]["mode"] != "ffmpeg709" {
        return Err(format!("max {worst}"));
    }
    Rounding::new(plan, frame)
        .judge(ours, golden)
        .map_err(|reason| format!("max {worst}, {reason}"))
}

fn shifted(image: &RgbImage) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        *image.get_pixel(x.saturating_sub(1), y)
    })
}

#[test]
fn the_rounding_rule_rejects_real_mistakes() {
    let Some(goldens) = goldens(&fixture(), FROZEN_COMBOS, &["screen.mov"]) else {
        return;
    };
    for name in ["ffmpeg709-fractional-backdrop", "zoom-ffmpeg709"] {
        let golden = &goldens.cases[name]
            .iter()
            .find(|(frame, _)| *frame == 45)
            .unwrap()
            .1;
        let right = plan(&goldens.root, name);
        let rounding = Rounding::new(&right, 45);
        let ours = rounding.layered.to_rgb8().unwrap();
        rounding.judge(&ours, golden).unwrap();

        let mut contrast = right.clone();
        contrast["clips"][0]["grade"]["contrast"] = json!(1.2 * 1.01);
        let wrong = Rounding::new(&contrast, 45);
        let drawn_wrong = wrong.layered.to_rgb8().unwrap();
        let refusal = wrong.judge(&drawn_wrong, golden).unwrap_err();
        println!("{name} contrast: {refusal}");

        let refusal = rounding.judge(&shifted(&ours), golden).unwrap_err();
        println!("{name} shift: {refusal}");
    }
    let golden = &goldens.cases["zoom-ffmpeg709"]
        .iter()
        .find(|(frame, _)| *frame == 45)
        .unwrap()
        .1;
    let right = plan(&goldens.root, "zoom-ffmpeg709");
    let mut unzoomed = right.clone();
    unzoomed.as_object_mut().unwrap().remove("zooms");
    let graded_first = drawn(&without_overlays(&unzoomed), 45);
    let scale = 1.0 / 1.8_f32;
    let view = Affine {
        a: scale,
        d: scale,
        tx: 640.0 * 0.3 - 320.0 * scale,
        ty: 360.0 * 0.4 - 180.0 * scale,
        ..Affine::IDENTITY
    };
    let mut swapped = graded_first.clone();
    swapped.show_canvas_through(&graded_first, view);
    let refusal = Rounding::new(&right, 45)
        .judge(&swapped.to_rgb8().unwrap(), golden)
        .unwrap_err();
    println!("zoom-ffmpeg709 graded before the zoom: {refusal}");
}

#[test]
fn the_edge_rule_rejects_a_moved_or_stronger_edge() {
    let Some(goldens) = goldens(&fixture(), FROZEN_COMBOS, &["screen.mov"]) else {
        return;
    };
    let name = "ffmpeg709-fractional-backdrop";
    let golden = &goldens.cases[name]
        .iter()
        .find(|(frame, _)| *frame == 45)
        .unwrap()
        .1;
    let right = plan(&goldens.root, name);
    let padded = padded_scale(&right, 0, 45);
    let only_edges = |wrong: &Rounding| {
        let drawn_wrong = wrong.layered.to_rgb8().unwrap();
        let mut ours = golden.clone();
        for (x, y, pixel) in ours.enumerate_pixels_mut() {
            if wrong.fades(x as usize, y as usize) {
                *pixel = *drawn_wrong.get_pixel(x, y);
            }
        }
        ours
    };

    let correct = Rounding::new(&right, 45);
    correct.judge(&only_edges(&correct), golden).unwrap();

    let mut nudged = right.clone();
    nudged["clips"][0]["keyframes"] =
        json!([{"time": 0, "x": 0.05 / CANVAS.0, "y": 0.05 / CANVAS.1}]);
    let moved = Rounding {
        padded,
        ..Rounding::new(&nudged, 45)
    };
    let refusal = moved.judge(&only_edges(&moved), golden).unwrap_err();
    println!("{name} moved by 0.05 px: {refusal}");

    let mut strong = Rounding::new(&right, 45);
    for y in 0..strong.raw.height {
        for x in 0..strong.raw.width {
            if !strong.fades(x, y) {
                continue;
            }
            let (raw, bare) = (strong.raw.pixel(x, y), strong.bare.pixel(x, y));
            let shown = [0, 1, 2]
                .map(|channel| (raw[channel] - bare[channel]).mul_add(1.01, bare[channel]));
            let encoded = shown.map(linear_to_video_gamma);
            let graded = eq709(encoded, strong.coefficients).map(video_gamma_to_linear);
            let opaque = |[red, green, blue]: [f32; 3]| [red, green, blue, 1.0];
            for canvas in [&mut strong.raw, &mut strong.layered_raw] {
                canvas.over(x, y, opaque(shown));
            }
            for canvas in [&mut strong.graded, &mut strong.layered] {
                canvas.over(x, y, opaque(graded));
            }
        }
    }
    let refusal = strong.judge(&only_edges(&strong), golden).unwrap_err();
    println!("{name} fade 1% too strong: {refusal}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_rounded_see_through_edge_is_held_to_the_edge_rule() {
    let Some(goldens) = goldens(&fixture(), FROZEN_COMBOS, &["screen.mov"]) else {
        return;
    };
    let golden = &goldens.cases["everything"]
        .iter()
        .find(|(frame, _)| *frame == 89)
        .unwrap()
        .1;
    let plan = plan(&goldens.root, "everything");
    let right = Rounding::new(&plan, 89);
    let drawn = right.layered.to_rgb8().unwrap();
    let used: Vec<(usize, usize)> = golden
        .enumerate_pixels()
        .filter(|(x, y, want)| {
            let got = drawn.get_pixel(*x, *y);
            right.fades(*x as usize, *y as usize)
                && (0..3).any(|channel| got.0[channel].abs_diff(want.0[channel]) > 2)
        })
        .map(|(x, y, _)| (x as usize, y as usize))
        .collect();
    assert_eq!(used.len(), 3, "{used:?}");
    for (x, y) in used {
        let want = golden.get_pixel(x as u32, y as u32).0;
        let raw = right.raw.pixel(x, y);
        assert!(raw[3] < 0.99, "{raw:?}");
        assert!(right.rounds(x, y, want, EDGE_NEAR).is_some());

        let further = right.source(x, y).map(|code| {
            let away = if (code + 0.5).fract() < 0.5 {
                0.05
            } else {
                -0.05
            };
            video_gamma_to_linear((code + away) / 255.0) * raw[3]
        });
        let mut moved = Rounding::new(&plan, 89);
        moved.raw.rows(y..y + 1, |_, row| {
            row[x] = [further[0], further[1], further[2], raw[3]];
        });
        assert!(moved.rounds(x, y, want, EDGE_NEAR).is_none());
        assert!(moved.judge(&drawn, golden).is_err());

        let mut solid = Rounding::new(&plan, 89);
        solid.raw.rows(y..y + 1, |_, row| row[x][3] = 1.0);
        assert!(solid.rounds(x, y, want, EDGE_NEAR).is_none());
        assert!(solid.judge(&drawn, golden).is_err());
    }
}

#[test]
fn a_slightly_wrong_native_grade_is_caught() {
    let Some(goldens) = goldens(&fixture(), FROZEN_COMBOS, &["screen.mov"]) else {
        return;
    };
    let name = "grade-fractional-backdrop";
    let golden = &goldens.cases[name]
        .iter()
        .find(|(frame, _)| *frame == 45)
        .unwrap()
        .1;
    let right = plan(&goldens.root, name);
    let ours = drawn(&right, 45).to_rgb8().unwrap();
    assert!(worst(&ours, golden) <= 2);
    assert!(worst(&shifted(&ours), golden) > 2);
    let settings: [&[&str]; 3] = [
        &["contrast"],
        &["saturation"],
        &["exposure", "brightness", "contrast", "saturation"],
    ];
    for changed in settings {
        let mut wrong = right.clone();
        for setting in changed {
            let grade = &mut wrong["clips"][0]["grade"][*setting];
            *grade = json!(grade.as_f64().unwrap() * 1.01);
        }
        let drawn_wrong = drawn(&wrong, 45).to_rgb8().unwrap();
        assert!(worst(&drawn_wrong, golden) > 2, "{changed:?}");
    }
}

#[test]
fn timeline_render_combines_layers_like_studio_goldens() {
    let shared = [
        "screen.mov",
        "screen.mov.cursor.json",
        "camera.mov",
        "wallpaper.png",
        "overlay.png",
    ];
    let Some(goldens) = goldens(&fixture(), FROZEN_COMBOS, &shared) else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let plan = plan(&goldens.root, name);
        let mut lean = Lean::default();
        rendered(name, &plan, frames, folder.path());
        for (frame, golden) in frames {
            if !cfg!(target_os = "macos") && (name.as_str(), *frame) == NEEDS_CORE_IMAGE {
                println!("skipped {name} f{frame}: only Core Image draws its blurred shadow");
                continue;
            }
            let path = folder
                .path()
                .join(name)
                .join(format!("frame-{frame:06}.png"));
            let ours = image::open(path).unwrap().to_rgb8();
            match matches_studio(name, &plan, *frame, &ours, golden) {
                Ok(found) => lean.include(found),
                Err(reason) => failures.push(format!("{name} f{frame}: {reason}")),
            }
        }
        if lean.one_sided() {
            failures.push(format!(
                "{name}: edge values lean one way, {} higher and {} lower",
                lean.higher, lean.lower
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
