use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::cursor_layer::{FloatRect, SPRITE, Scene, SceneClip, layers};
use super::h264::{Clip, Frames, Picture};
use super::linear::{FrameTime, LinearCanvas, Output};

const RATE: (u32, u32) = (30, 1);
const LISTED: usize = 24;
const SUMS: &str = "SHA256SUMS";
const PIXELS: &str = "PIXELS.sha256";
const FROZEN: &str = "KIMOYO_CURSOR_GOLDENS";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/cursor")
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            text.push_str(&format!("{byte:02x}"));
            text
        })
}

fn files_under(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, root, out);
        } else {
            let relative = path.strip_prefix(root).unwrap();
            out.insert(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn check_sums(root: &Path) {
    let listed: BTreeMap<String, String> = std::fs::read_to_string(root.join(SUMS))
        .unwrap()
        .lines()
        .map(|line| {
            let (sum, name) = line.split_once("  ").unwrap();
            (name.to_owned(), sum.to_owned())
        })
        .collect();
    let mut present = BTreeSet::new();
    files_under(root, root, &mut present);
    present.remove(SUMS);
    let expected: BTreeSet<String> = listed.keys().cloned().collect();
    let missing: Vec<_> = expected.difference(&present).collect();
    let extra: Vec<_> = present.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "fixture files differ from {SUMS}: missing {missing:?}, extra {extra:?}"
    );
    for (name, sum) in &listed {
        let bytes = std::fs::read(root.join(name)).unwrap();
        assert_eq!(&hex(&bytes), sum, "{name} does not match {SUMS}");
    }
}

fn layout(image: &DynamicImage) -> &'static str {
    match image {
        DynamicImage::ImageLuma8(_) => "l8",
        DynamicImage::ImageLumaA8(_) => "la8",
        DynamicImage::ImageRgb8(_) => "rgb8",
        DynamicImage::ImageRgba8(_) => "rgba8",
        DynamicImage::ImageLuma16(_) => "l16",
        DynamicImage::ImageLumaA16(_) => "la16",
        DynamicImage::ImageRgb16(_) => "rgb16",
        DynamicImage::ImageRgba16(_) => "rgba16",
        DynamicImage::ImageRgb32F(_) => "rgb32f",
        DynamicImage::ImageRgba32F(_) => "rgba32f",
        _ => "other",
    }
}

fn pixel_line(image: &DynamicImage) -> String {
    format!(
        "{} {}x{} {}",
        layout(image),
        image.width(),
        image.height(),
        hex(image.as_bytes())
    )
}

fn expected_pixels(fixture: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(fixture.join(PIXELS))
        .unwrap()
        .lines()
        .map(|line| {
            let (head, name) = line.split_once("  ").unwrap();
            assert_eq!(head.split(' ').count(), 3, "bad {PIXELS} line {line:?}");
            (name.to_owned(), head.to_owned())
        })
        .collect()
}

fn frozen_frames(root: &Path) -> Vec<String> {
    let mut found = BTreeSet::new();
    files_under(root, root, &mut found);
    found
        .into_iter()
        .filter(|name| {
            name.split_once('/')
                .is_some_and(|(_, file)| !file.contains('/') && frame_number(file).is_some())
        })
        .collect()
}

fn checked_pictures(
    root: &Path,
    names: &[String],
    expected: &BTreeMap<String, String>,
) -> BTreeMap<String, DynamicImage> {
    let mut out = BTreeMap::new();
    for name in names {
        let image = image::open(root.join(name)).unwrap();
        if let Some(want) = expected.get(name) {
            assert_eq!(
                &pixel_line(&image),
                want,
                "decoded pixels of {name} differ from {PIXELS}"
            );
        }
        out.insert(name.clone(), image);
    }
    out
}

fn decode(clip: &Clip, wanted: &[usize]) -> HashMap<usize, Picture> {
    let jobs = clip.sparse_jobs(wanted).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some(item) = frames.next()? {
            out.push(item);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn scene(root: &Path, width: usize, height: usize, length: u64) -> Scene {
    Scene {
        width,
        height,
        rate: RATE,
        videos: vec![("screen".to_owned(), root.join("screen.mov"))],
        clips: vec![SceneClip {
            source: "screen".to_owned(),
            start: 0,
            end: length,
            from: 0.0,
            speed: 1.0,
            crop: FloatRect::WHOLE,
            drawn: FloatRect {
                x: 0.0,
                y: 0.0,
                width: width as f64,
                height: height as f64,
            },
        }],
    }
}

fn plan(name: &str) -> Value {
    let track = json!([{ "source": "screen" }]);
    match name {
        "pointer" => json!({"tracks": track, "scale": 1, "smooth": false, "highlight": true}),
        "large-smooth" => json!({"tracks": track, "scale": 2.5, "smooth": true}),
        "halo-only" => json!({"tracks": track, "pointer": false, "highlight": true}),
        other => panic!("no plan for the golden case {other}"),
    }
}

fn frame_number(name: &str) -> Option<u64> {
    name.strip_prefix("frame-")?
        .strip_suffix(".png")?
        .parse()
        .ok()
}

#[derive(Default)]
struct Stats {
    worst: u8,
    above_one: usize,
    above_two: usize,
    span: Option<(u32, u32, u32, u32)>,
    places: Vec<String>,
}

impl Stats {
    fn add(&mut self, frame: u64, (x, y): (u32, u32), delta: u8, ours: [u8; 3], golden: [u8; 3]) {
        self.worst = self.worst.max(delta);
        self.above_one += usize::from(delta > 1);
        if delta <= 2 {
            return;
        }
        self.above_two += 1;
        self.span = Some(match self.span {
            Some((left, top, right, bottom)) => {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }
            None => (x, y, x, y),
        });
        if self.places.len() < LISTED {
            self.places.push(format!(
                "f{frame} ({x},{y}) d{delta} ours {ours:?} golden {golden:?}"
            ));
        }
    }

    fn report(&self, label: &str) {
        let span = self
            .span
            .map_or_else(String::new, |(left, top, right, bottom)| {
                format!(", >2 within x {left}..={right} y {top}..={bottom}")
            });
        println!(
            "  {label}: max {}, >1 {}, >2 {}{span}",
            self.worst, self.above_one, self.above_two
        );
        for place in &self.places {
            println!("    {place}");
        }
    }
}

#[derive(Default)]
struct Tally {
    overlay: Stats,
    screen: Stats,
    frames: Vec<String>,
}

impl Tally {
    fn add(&mut self, frame: u64, ours: &RgbImage, golden: &RgbImage, touched: &[bool]) {
        let (mut overlay_worst, mut screen_worst, mut covered) = (0, 0, 0);
        for (x, y, want) in golden.enumerate_pixels() {
            let got = ours.get_pixel(x, y);
            let delta = (0..3)
                .map(|channel| got.0[channel].abs_diff(want.0[channel]))
                .max()
                .unwrap_or(0);
            if touched[y as usize * golden.width() as usize + x as usize] {
                covered += 1;
                overlay_worst = overlay_worst.max(delta);
                self.overlay.add(frame, (x, y), delta, got.0, want.0);
            } else {
                screen_worst = screen_worst.max(delta);
                self.screen.add(frame, (x, y), delta, got.0, want.0);
            }
        }
        self.frames.push(format!(
            "f{frame}: {covered} overlay pixels, overlay max {overlay_worst}, screen max {screen_worst}"
        ));
    }
}

#[test]
fn cursor_layers_match_studio_goldens() {
    let fixture = fixture();
    let frozen = std::env::var_os(FROZEN).map(PathBuf::from);
    if frozen.is_none() && !fixture.is_dir() {
        println!(
            "skipped: {} is not here, as in a published crate",
            fixture.display()
        );
        return;
    }
    check_sums(&fixture);
    let expected = expected_pixels(&fixture);
    let root = frozen.clone().unwrap_or_else(|| fixture.clone());
    let names: Vec<String> = match &frozen {
        Some(root) => frozen_frames(root),
        None => expected.keys().cloned().collect(),
    };
    for shared in ["screen.mov", "screen.mov.cursor.json"] {
        assert_eq!(
            std::fs::read(root.join(shared)).unwrap(),
            std::fs::read(fixture.join(shared)).unwrap(),
            "{shared} differs from the committed fixture"
        );
    }
    let pictures = checked_pictures(&root, &names, &expected);
    println!(
        "goldens: {} ({} frames)",
        if frozen.is_some() {
            "frozen folder"
        } else {
            "committed fixture"
        },
        names.iter().filter(|name| name.contains("/frame-")).count()
    );
    assert_eq!(
        std::fs::read(root.join("sprite/pointer-64x96-rgba-premultiplied.raw")).unwrap(),
        SPRITE,
        "the embedded pointer sprite differs from the golden one"
    );
    let mut cases: BTreeMap<&str, Vec<(u64, RgbImage)>> = BTreeMap::new();
    for (name, image) in &pictures {
        let Some((case, file)) = name.split_once('/') else {
            continue;
        };
        if let Some(frame) = frame_number(file) {
            cases
                .entry(case)
                .or_default()
                .push((frame, image.to_rgb8()));
        }
    }
    assert!(!cases.is_empty(), "no golden frames in {PIXELS}");
    let (width, height) = cases
        .values()
        .flatten()
        .map(|(_, image)| (image.width() as usize, image.height() as usize))
        .next()
        .unwrap();
    let clip = Clip::open(&root.join("screen.mov")).unwrap();
    let sample_of = |frame: u64| {
        clip.frame_at(clip.first_pts() + frame as f64 * f64::from(RATE.1) / f64::from(RATE.0))
    };
    let all: Vec<u64> = cases.values().flatten().map(|(frame, _)| *frame).collect();
    let length = all.iter().max().map_or(1, |last| last + 1);
    let mut wanted: Vec<usize> = all.iter().map(|frame| sample_of(*frame)).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let decoded = decode(&clip, &wanted);
    let scene = scene(&root, width, height, length);
    let mut failures = Vec::new();
    for (name, frames) in &cases {
        let (pointer, halo) = layers(&plan(name), &scene).unwrap();
        let mut tally = Tally::default();
        for (frame, golden) in frames {
            let picture = decoded[&sample_of(*frame)].clone().limited(clip.color);
            let screen = LinearCanvas::from_picture(&picture, Output::Rec709);
            let mut canvas = screen.clone();
            let time = FrameTime {
                frame: *frame,
                seconds: *frame as f64 * f64::from(RATE.1) / f64::from(RATE.0),
            };
            for layer in [&pointer, &halo].into_iter().flatten() {
                layer.draw(time, &mut canvas).unwrap();
            }
            let ours = canvas.to_rgb8().unwrap();
            assert_eq!(golden.dimensions(), ours.dimensions());
            let touched: Vec<bool> = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .map(|(x, y)| screen.pixel(x, y) != canvas.pixel(x, y))
                .collect();
            tally.add(*frame, &ours, golden, &touched);
        }
        println!("{name}: {} frames", frames.len());
        for line in &tally.frames {
            println!("  {line}");
        }
        tally.overlay.report("overlay pixels");
        tally.screen.report("screen-only pixels");
        let worst = tally.overlay.worst.max(tally.screen.worst);
        if worst > 2 {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
