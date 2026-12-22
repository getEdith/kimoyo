use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbImage};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::h264::{Clip, Frames, Picture};
use super::linear::{FrameTime, Layer, LinearCanvas, Output, Region};
use crate::spec::validate;

const LISTED: usize = 24;
const SUMS: &str = "SHA256SUMS";
const PIXELS: &str = "PIXELS.sha256";

pub(super) fn hex(bytes: &[u8]) -> String {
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

pub(super) fn check_sums(root: &Path) {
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

pub(super) fn expected_pixels(fixture: &Path) -> BTreeMap<String, String> {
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

pub(super) fn frame_number(name: &str) -> Option<u64> {
    name.strip_prefix("frame-")?
        .strip_suffix(".png")?
        .parse()
        .ok()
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

pub(super) fn checked_pictures(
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

pub(super) struct Goldens {
    pub root: PathBuf,
    pub cases: BTreeMap<String, Vec<(u64, RgbImage)>>,
    pub size: (usize, usize),
}

pub(super) fn goldens(fixture: &Path, frozen_var: &str, shared: &[&str]) -> Option<Goldens> {
    let frozen = std::env::var_os(frozen_var).map(PathBuf::from);
    if frozen.is_none() && !fixture.is_dir() {
        println!(
            "skipped: {} is not here, as in a published crate",
            fixture.display()
        );
        return None;
    }
    check_sums(fixture);
    let expected = expected_pixels(fixture);
    let root = frozen.clone().unwrap_or_else(|| fixture.to_path_buf());
    let names: Vec<String> = match &frozen {
        Some(root) => frozen_frames(root),
        None => expected.keys().cloned().collect(),
    };
    for file in shared {
        assert_eq!(
            std::fs::read(root.join(file)).unwrap(),
            std::fs::read(fixture.join(file)).unwrap(),
            "{file} differs from the committed fixture"
        );
    }
    let pictures = checked_pictures(&root, &names, &expected);
    let mut cases: BTreeMap<String, Vec<(u64, RgbImage)>> = BTreeMap::new();
    for (name, image) in &pictures {
        let Some((case, file)) = name.split_once('/') else {
            continue;
        };
        if let Some(frame) = frame_number(file) {
            cases
                .entry(case.to_owned())
                .or_default()
                .push((frame, image.to_rgb8()));
        }
    }
    assert!(!cases.is_empty(), "no golden frames in {PIXELS}");
    println!(
        "goldens: {} ({} frames)",
        if frozen.is_some() {
            "frozen folder"
        } else {
            "committed fixture"
        },
        cases.values().map(Vec::len).sum::<usize>()
    );
    let size = cases
        .values()
        .flatten()
        .map(|(_, image)| (image.width() as usize, image.height() as usize))
        .next()
        .unwrap();
    Some(Goldens { root, cases, size })
}

pub(super) fn frame_time(frame: u64, (num, den): (u32, u32)) -> FrameTime {
    FrameTime {
        frame,
        seconds: frame as f64 * f64::from(den) / f64::from(num),
    }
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

pub(super) fn screens(path: &Path, frames: &[u64], rate: (u32, u32)) -> HashMap<u64, LinearCanvas> {
    let clip = Clip::open(path).unwrap();
    let sample_of = |frame: u64| clip.frame_at(clip.first_pts() + frame_time(frame, rate).seconds);
    let mut wanted: Vec<usize> = frames.iter().map(|frame| sample_of(*frame)).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let decoded = decode(&clip, &wanted);
    frames
        .iter()
        .map(|frame| {
            let picture = decoded[&sample_of(*frame)].clone().limited(clip.color);
            (*frame, LinearCanvas::from_picture(&picture, Output::Rec709))
        })
        .collect()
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

fn inside(region: Region, x: usize, y: usize) -> bool {
    (region.x..region.x + region.width).contains(&x)
        && (region.y..region.y + region.height).contains(&y)
}

pub(super) fn compare(
    name: &str,
    frames: &[(u64, RgbImage)],
    screens: &HashMap<u64, LinearCanvas>,
    rate: (u32, u32),
    layers: &[&dyn Layer],
) -> u8 {
    let mut tally = Tally::default();
    for (frame, golden) in frames {
        let screen = &screens[frame];
        let mut canvas = screen.clone();
        let time = frame_time(*frame, rate);
        let mut bounds = Vec::new();
        for layer in layers {
            if layer.active(time) {
                bounds.extend(layer.bounds(time));
            }
            layer.draw(time, &mut canvas).unwrap();
        }
        let ours = canvas.to_rgb8().unwrap();
        assert_eq!(golden.dimensions(), ours.dimensions());
        let (width, height) = (canvas.width, canvas.height);
        let mut touched = vec![false; width * height];
        for y in 0..height {
            for x in 0..width {
                if screen.pixel(x, y) != canvas.pixel(x, y) {
                    touched[y * width + x] = true;
                    assert!(
                        bounds.iter().any(|region| inside(*region, x, y)),
                        "{name} f{frame}: ({x}, {y}) changed outside every active layer's bounds"
                    );
                }
            }
        }
        tally.add(*frame, &ours, golden, &touched);
    }
    println!("{name}: {} frames", frames.len());
    for line in &tally.frames {
        println!("  {line}");
    }
    tally.overlay.report("overlay pixels");
    tally.screen.report("screen-only pixels");
    tally.overlay.worst.max(tally.screen.worst)
}

pub(super) fn compare_images(name: &str, pairs: &[(u64, RgbImage, &RgbImage)]) -> u8 {
    let mut stats = Stats::default();
    for (frame, ours, golden) in pairs {
        assert_eq!(golden.dimensions(), ours.dimensions(), "{name} f{frame}");
        for (x, y, want) in golden.enumerate_pixels() {
            let got = ours.get_pixel(x, y);
            let delta = (0..3)
                .map(|channel| got.0[channel].abs_diff(want.0[channel]))
                .max()
                .unwrap_or(0);
            stats.add(*frame, (x, y), delta, got.0, want.0);
        }
    }
    println!("{name}: {} frames", pairs.len());
    stats.report("all pixels");
    stats.worst
}

pub(super) fn render(plan: &Value, frames: &[u64], folder: &Path) {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let args = json!({
        "plan": plan.to_string(),
        "mode": "frames",
        "frames": frames.iter().map(u64::to_string).collect::<Vec<_>>(),
        "output": folder,
    });
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap()).unwrap();
}

pub(super) fn rendered(name: &str, plan: &Value, frames: &[(u64, RgbImage)], folder: &Path) -> u8 {
    let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
    let out = folder.join(name);
    render(plan, &numbers, &out);
    frames
        .iter()
        .map(|(frame, golden)| {
            let ours = image::open(out.join(format!("frame-{frame:06}.png")))
                .unwrap()
                .to_rgb8();
            compare_images(&format!("{name} f{frame}"), &[(*frame, ours, golden)])
        })
        .max()
        .unwrap_or(0)
}

pub(super) fn check_cases(goldens: &Goldens, plan: impl Fn(&str) -> Value) {
    check_cases_within(goldens, plan, |_, worst| worst <= 2);
}

pub(super) fn check_cases_within(
    goldens: &Goldens,
    plan: impl Fn(&str) -> Value,
    matches: impl Fn(&str, u8) -> bool,
) {
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        let worst = rendered(name, &plan(name), frames, folder.path());
        if !matches(name, worst) {
            failures.push(format!("{name} max {worst}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
