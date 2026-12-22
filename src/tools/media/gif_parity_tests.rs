use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use image::{AnimationDecoder, RgbImage};
use serde_json::{Map, Value, json};

use super::gif_writer::to_srgb;
use super::parity_support::{check_sums, checked_pictures, expected_pixels, hex};
use super::timeline::ColorSpace;
use super::timeline_gif::{picks, shrink};
use crate::spec::validate;

const FROZEN: &str = "KIMOYO_GIF_GOLDENS";
const MIN_PSNR: f64 = 24.0;
const MAX_SOFT_RMSE: f64 = 14.0;
const MAX_SOFT_PEAK: f64 = 90.0;
const SOFT_RADIUS: usize = 2;
const CAPTION: (u64, u64) = (6, 25);
const CAPTION_AT_640: Area = Area {
    left: 134,
    top: 271,
    right: 161,
    bottom: 286,
};
const CAPTION_AT_320: Area = Area {
    left: 65,
    top: 134,
    right: 82,
    bottom: 145,
};

#[derive(Clone, Copy)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn holds(&self, x: usize, y: usize) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }
}

fn caption_area(width: u32) -> Area {
    match width {
        640 => CAPTION_AT_640,
        320 => CAPTION_AT_320,
        _ => panic!("no caption area is written down for a {width} pixel wide GIF"),
    }
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/gif")
}

fn plan(root: &Path, caption: Option<(u64, u64)>) -> Value {
    let annotations: Vec<Value> = caption
        .into_iter()
        .map(|(start, end)| {
            json!({
                "start": start, "end": end,
                "position": {"x": 50, "y": 80},
                "size": {"width": 60, "height": 12},
                "text": {"content": "GIF"}
            })
        })
        .collect();
    json!({
        "version": 2,
        "canvas": {
            "width": 640, "height": 360, "fps": {"num": 30, "den": 1},
            "frames": 30, "background": "#101014"
        },
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": [{"source": "screen", "start": 0, "end": 30}],
        "backdrop": {"padding": 6},
        "annotations": annotations,
    })
}

struct Decoded {
    size: (u32, u32),
    delays: Vec<f64>,
    loop_count: u32,
    frames: Vec<RgbImage>,
}

fn decode(path: &Path) -> Decoded {
    let bytes = std::fs::read(path).unwrap();
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut reader = options.read_info(bytes.as_slice()).unwrap();
    let size = (u32::from(reader.width()), u32::from(reader.height()));
    let mut delays = Vec::new();
    while let Some(frame) = reader.read_next_frame().unwrap() {
        delays.push(f64::from(frame.delay) / 100.0);
    }
    let loop_count = match reader.repeat() {
        gif::Repeat::Infinite => 0,
        gif::Repeat::Finite(0) => 1,
        gif::Repeat::Finite(count) => u32::from(count),
    };
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap();
    let frames = decoder
        .into_frames()
        .map(|frame| image::DynamicImage::ImageRgba8(frame.unwrap().into_buffer()).to_rgb8())
        .collect();
    Decoded {
        size,
        delays,
        loop_count,
        frames,
    }
}

fn soft(image: &RgbImage, radius: usize, keep: &dyn Fn(usize, usize) -> bool) -> Vec<f64> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let raw = image.as_raw();
    let mut out = Vec::new();
    for y in 0..height {
        let rows = y.saturating_sub(radius)..(y + radius + 1).min(height);
        for x in 0..width {
            if !keep(x, y) {
                continue;
            }
            let columns = x.saturating_sub(radius)..(x + radius + 1).min(width);
            let (mut sums, mut count) = ([0.0; 3], 0.0);
            for row in rows.clone() {
                for column in columns.clone().filter(|column| keep(*column, row)) {
                    count += 1.0;
                    for (channel, sum) in sums.iter_mut().enumerate() {
                        *sum += f64::from(raw[(row * width + column) * 3 + channel]);
                    }
                }
            }
            out.extend(sums.map(|sum| sum / count));
        }
    }
    out
}

struct Score {
    label: String,
    psnr: f64,
    rmse: f64,
    peak: f64,
}

impl Score {
    fn missed(&self) -> bool {
        self.psnr < MIN_PSNR || self.rmse > MAX_SOFT_RMSE || self.peak > MAX_SOFT_PEAK
    }
}

impl std::fmt::Display for Score {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "{}: PSNR {:.2} dB, {SOFT_RADIUS}-pixel box RMSE {:.3}, worst {:.1}",
            self.label, self.psnr, self.rmse, self.peak
        )
    }
}

fn report(name: &str, path: &str, scores: &[Score]) {
    let psnr = scores.iter().map(|s| s.psnr).fold(f64::INFINITY, f64::min);
    let rmse = scores.iter().map(|s| s.rmse).fold(0.0, f64::max);
    let peak = scores.iter().map(|s| s.peak).fold(0.0, f64::max);
    let over = scores.iter().filter(|score| score.missed()).count();
    let line = format!(
        "GIF against Studio, {path}, {name}: lowest PSNR {psnr:.2} dB (limit {MIN_PSNR}), \
         highest box RMSE {rmse:.3} (limit {MAX_SOFT_RMSE}), worst {peak:.1} (limit {MAX_SOFT_PEAK}), \
         {over} of {} comparisons over\n",
        scores.len()
    );
    std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes()).unwrap();
}

fn score(
    ours: &RgbImage,
    wanted: &RgbImage,
    label: &str,
    keep: &dyn Fn(usize, usize) -> bool,
) -> Score {
    assert_eq!(ours.dimensions(), wanted.dimensions());
    let (exact_ours, exact_wanted) = (soft(ours, 0, keep), soft(wanted, 0, keep));
    let mse = exact_ours
        .iter()
        .zip(&exact_wanted)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        / exact_ours.len() as f64;
    let psnr = if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    };
    let (a, b) = (
        soft(ours, SOFT_RADIUS, keep),
        soft(wanted, SOFT_RADIUS, keep),
    );
    let (sum, peak) = a.iter().zip(&b).fold((0.0, 0.0f64), |(sum, peak), (x, y)| {
        (sum + (x - y).powi(2), peak.max((x - y).abs()))
    });
    let rmse = (sum / a.len() as f64).sqrt();
    let score = Score {
        label: label.to_owned(),
        psnr,
        rmse,
        peak,
    };
    println!("  {score}");
    score
}

fn scores(
    ours: &[RgbImage],
    studio: &[RgbImage],
    uncompressed: &[RgbImage],
    apart: bool,
) -> Vec<Score> {
    assert_eq!(ours.len(), studio.len());
    assert_eq!(ours.len(), uncompressed.len());
    ours.iter()
        .zip(studio)
        .zip(uncompressed)
        .enumerate()
        .flat_map(|(index, ((ours, studio), uncompressed))| {
            if !apart {
                return vec![score(ours, studio, &format!("frame {index}"), &|_, _| true)];
            }
            let area = caption_area(ours.width());
            vec![
                score(
                    ours,
                    studio,
                    &format!("frame {index} around the caption, against Studio"),
                    &|x, y| !area.holds(x, y),
                ),
                score(
                    ours,
                    uncompressed,
                    &format!("frame {index} caption, against the uncompressed picture"),
                    &|x, y| area.holds(x, y),
                ),
            ]
        })
        .collect()
}

fn run(args: &Value) {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap()).unwrap();
}

fn render(plan: &Value, settings: &Value, path: &Path) {
    let mut args = json!({
        "plan": plan.to_string(),
        "mode": "gif",
        "gif_fps": settings["fps"],
        "max_width": settings["maxWidth"],
        "output": path,
    });
    if settings["loop"] == json!(false) {
        args["play_once"] = json!(true);
    }
    run(&args);
}

fn uncompressed(plan: &Value, frames: &[u64], size: (u32, u32), folder: &Path) -> Vec<RgbImage> {
    let names: Vec<String> = frames.iter().map(u64::to_string).collect();
    run(&json!({
        "plan": plan.to_string(),
        "mode": "frames",
        "frames": names,
        "output": folder,
    }));
    let mut resizer = fast_image_resize::Resizer::new();
    frames
        .iter()
        .map(|frame| {
            let picture = image::open(folder.join(format!("frame-{frame:06}.png"))).unwrap();
            let picture = shrink(picture.to_rgb8(), size, &mut resizer).unwrap();
            RgbImage::from_raw(size.0, size.1, to_srgb(&picture, ColorSpace::Rec709)).unwrap()
        })
        .collect()
}

#[test]
fn timeline_render_writes_gifs_like_studio() {
    compare_with_studio("usual colours");
}

#[cfg(target_os = "macos")]
#[test]
fn gifs_look_like_studio_without_the_rec709_colour_space() {
    use super::gif_image_io::WITHOUT_CORE_MEDIA_709;
    WITHOUT_CORE_MEDIA_709.set(true);
    compare_with_studio("sRGB fallback");
    WITHOUT_CORE_MEDIA_709.set(false);
}

fn compare_with_studio(color_path: &str) {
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
    let root = frozen.unwrap_or_else(|| fixture.clone());
    for shared in ["screen.mov", "manifest.json"] {
        assert_eq!(
            std::fs::read(root.join(shared)).unwrap(),
            std::fs::read(fixture.join(shared)).unwrap(),
            "{shared} differs from the committed fixture"
        );
    }
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap())
            .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for golden in manifest["goldens"].as_array().unwrap() {
        let name = golden["name"].as_str().unwrap();
        let path = folder.path().join(format!("{name}.gif"));
        let settings = &golden["settings"];
        render(&plan(&root, Some(CAPTION)), settings, &path);
        let ours = decode(&path);
        let studio = decode(&root.join(golden["gif"].as_str().unwrap()));
        let want_delays: Vec<f64> = golden["frame_delays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|delay| (delay.as_f64().unwrap() * 100.0).round() / 100.0)
            .collect();
        let size = (
            golden["decoded_size"]["width"].as_u64().unwrap() as u32,
            golden["decoded_size"]["height"].as_u64().unwrap() as u32,
        );
        let bytes = std::fs::read(&path).unwrap();
        println!(
            "{name}: {} frames, delay {:?} s, loop count {}, {}x{}, {} bytes, identical to Studio's: {}",
            ours.frames.len(),
            ours.delays.first(),
            ours.loop_count,
            ours.size.0,
            ours.size.1,
            bytes.len(),
            hex(&bytes) == golden["gif_sha256"].as_str().unwrap()
        );
        assert_eq!(
            ours.frames.len() as u64,
            golden["frame_count"].as_u64().unwrap(),
            "{name} frame count"
        );
        assert_eq!(ours.delays, want_delays, "{name} delays");
        assert_eq!(
            u64::from(ours.loop_count),
            golden["loop_count"].as_u64().unwrap(),
            "{name} loop count"
        );
        assert_eq!(ours.size, size, "{name} decoded size");
        assert_eq!(
            studio.frames.len(),
            ours.frames.len(),
            "{name} golden frame count"
        );
        let names: Vec<String> = golden["decoded_frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|index| format!("{name}/gif-frame-{:04}.png", index.as_u64().unwrap()))
            .collect();
        let pictures: BTreeMap<String, image::DynamicImage> =
            checked_pictures(&root, &names, &expected);
        for (index, file) in golden["decoded_frames"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&names)
        {
            let index = index.as_u64().unwrap() as usize;
            assert_eq!(
                pictures[file].to_rgb8(),
                studio.frames[index],
                "{file} differs from frame {index} of Studio's GIF as decoded here"
            );
        }
        let fps = settings["fps"].as_u64().unwrap();
        let shown = picks(30, (30, 1), fps as u32);
        let pictures_of = |caption: Option<(u64, u64)>, folder_name: &str| {
            let stills = folder.path().join(format!("{name}-{folder_name}"));
            uncompressed(&plan(&root, caption), &shown, size, &stills)
        };
        let captioned = pictures_of(Some(CAPTION), "captioned");
        let bare = pictures_of(None, "bare");
        let area = caption_area(size.0);
        for (index, (with, without)) in captioned.iter().zip(&bare).enumerate() {
            let changed = with
                .enumerate_pixels()
                .zip(without.pixels())
                .filter(|((_, _, a), b)| a != b)
                .map(|((x, y, _), _)| (x as usize, y as usize));
            let outside: Vec<_> = changed.filter(|&(x, y)| !area.holds(x, y)).collect();
            assert!(
                outside.is_empty(),
                "{name} frame {index}: the caption reaches past its area at {outside:?}"
            );
        }
        let apart = cfg!(not(target_os = "macos"));
        let found = scores(&ours.frames, &studio.frames, &captioned, apart);
        report(name, color_path, &found);
        failures.extend(
            found
                .iter()
                .filter(|score| score.missed())
                .map(|score| format!("{name} {score}")),
        );
        let late = 30 / fps;
        for (wrong, caption) in [
            ("missing", None),
            ("one frame late", Some((CAPTION.0 + late, CAPTION.1 + late))),
        ] {
            println!("{name} with its caption {wrong}:");
            let path = folder.path().join(format!("{name}-wrong.gif"));
            render(&plan(&root, caption), settings, &path);
            let found = scores(&decode(&path).frames, &studio.frames, &captioned, apart);
            std::fs::remove_file(&path).unwrap();
            assert!(
                found.iter().any(Score::missed),
                "{name} passes with its caption {wrong}"
            );
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
