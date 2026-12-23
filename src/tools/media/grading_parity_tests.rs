use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Map, Value, json};
#[cfg(target_os = "macos")]
use sha2::{Digest, Sha256};

#[cfg(target_os = "macos")]
use super::h264::Picture;
use super::parity_support::{compare_images, goldens};
use crate::spec::validate;

const FROZEN: &str = "KIMOYO_GRADING_GOLDENS";
const LENGTH: u64 = 60;
#[cfg(target_os = "macos")]
const GOLDEN_MACHINE_SHA256: &str =
    "d19f565807a3916cc4f39b9d02b77826440b31e99a6c65bbf08751c78e82fa06";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/grading")
}

fn grade(name: &str) -> Value {
    let ffmpeg = |domain: &str| json!({"mode": "ffmpeg709", "brightness": 0.1, "contrast": 1.2, "saturation": 1.4, "domain": domain});
    match name {
        "native" | "p3-native" => {
            json!({"exposure": 0.5, "brightness": 0.05, "contrast": 1.3, "saturation": 1.6})
        }
        "ffmpeg709-srgb" => ffmpeg("srgb"),
        "ffmpeg709-bt709" => ffmpeg("bt709"),
        "ffmpeg709-bt709-to-srgb" => ffmpeg("bt709-to-srgb"),
        _ => Value::Null,
    }
}

pub(super) fn plan(name: &str, root: &Path, (width, height): (usize, usize)) -> Value {
    let mut clip = json!({"source": "screen", "start": 0, "end": LENGTH, "mute": true});
    let graded = grade(name);
    if !graded.is_null() {
        clip["grade"] = graded;
    }
    match name {
        "keyframes-fill" => {
            clip["fit"] = json!("fill");
            clip["keyframes"] = json!([
                {"time": 0, "scale": 1},
                {"time": 1, "scale": 1.5, "x": 0.1, "y": -0.05, "rotation": 15, "ease": "smooth"},
                {"time": 2, "scale": 1}
            ]);
        }
        "original-background" => {
            clip["keyframes"] = json!([{"time": 0, "scale": 0.6}]);
            clip["background"] = json!({"fit": "fill", "blur": 30});
        }
        "crop" => clip["crop"] = json!({"x": 0.25, "y": 0.25, "width": 0.5, "height": 0.5}),
        _ => {}
    }
    let color = if name.starts_with("p3-") {
        "display-p3"
    } else {
        "rec709"
    };
    json!({
        "version": 2,
        "canvas": {
            "width": width, "height": height, "fps": {"num": 30, "den": 1},
            "frames": LENGTH, "background": "#171b25", "color": color
        },
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": [clip],
    })
}

pub(super) fn render(plan: &Value, frames: &[u64], folder: &Path) -> Value {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let args = json!({
        "plan": plan.to_string(),
        "mode": "frames",
        "frames": frames.iter().map(u64::to_string).collect::<Vec<_>>(),
        "output": folder,
    });
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap())
        .unwrap()
        .data
}

fn cicp(path: &Path) -> Option<[u8; 4]> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let reader = decoder.read_info().unwrap();
    reader.info().coding_independent_code_points.map(|points| {
        [
            points.color_primaries,
            points.transfer_function,
            points.matrix_coefficients,
            u8::from(points.is_video_full_range_image),
        ]
    })
}

#[cfg(target_os = "macos")]
fn reference() -> Picture {
    let (width, height) = (64, 32);
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let y = (0..height)
        .flat_map(|row| (0..width).map(move |column| (16 + (column * 7 + row * 13) % 220) as u8))
        .collect();
    let u = (0..chroma_height)
        .flat_map(|row| {
            (0..chroma_width).map(move |column| {
                if (column / 4 + row / 4) % 2 == 0 {
                    40
                } else {
                    220
                }
            })
        })
        .collect();
    let v = (0..chroma_height)
        .flat_map(|row| {
            (0..chroma_width).map(move |column| (16 + (column * 29 + row * 5) % 225) as u8)
        })
        .collect();
    Picture {
        width,
        height,
        y,
        u,
        v,
    }
}

#[cfg(target_os = "macos")]
fn converts_like_the_golden_machine() -> bool {
    let Some(converted) = super::vt_transfer::to_display_p3(&reference()).unwrap() else {
        println!("videotoolbox is unavailable on this machine");
        return false;
    };
    let digest = Sha256::new()
        .chain_update(&converted.y)
        .chain_update(&converted.u)
        .chain_update(&converted.v)
        .finalize()
        .iter()
        .fold(String::new(), |mut text, byte| {
            text.push_str(&format!("{byte:02x}"));
            text
        });
    if digest == GOLDEN_MACHINE_SHA256 {
        println!("videotoolbox on this machine converts like the golden machine");
        return true;
    }
    println!("videotoolbox on this machine differs from the golden machine (sha {digest})");
    false
}

#[cfg(not(target_os = "macos"))]
fn converts_like_the_golden_machine() -> bool {
    false
}

fn bar(name: &str, portable: bool) -> u8 {
    match name {
        "p3-plain" if portable => 25,
        "p3-native" if portable => 96,
        _ => 2,
    }
}

fn ties(name: &str) -> usize {
    if name == "ffmpeg709-srgb" { 2 } else { 0 }
}

fn over_two(pairs: &[(u64, RgbImage, &RgbImage)]) -> usize {
    pairs
        .iter()
        .map(|(_, ours, golden)| {
            ours.pixels()
                .zip(golden.pixels())
                .filter(|(got, want)| {
                    (0..3).any(|channel| got.0[channel].abs_diff(want.0[channel]) > 2)
                })
                .count()
        })
        .sum()
}

#[test]
fn timeline_render_grades_like_studio() {
    let Some(goldens) = goldens(&fixture(), FROZEN, &["screen.mov"]) else {
        return;
    };
    let golden_machine = converts_like_the_golden_machine();
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (name, frames) in &goldens.cases {
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) && name.starts_with("p3-") {
            println!(
                "{name}: skipped, because Studio does not run on Intel Macs and Apple's Display P3 conversion differs there"
            );
            continue;
        }
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        let out = folder.path().join(name);
        let report = render(&plan(name, &goldens.root, goldens.size), &numbers, &out);
        let conversion = report["display_p3_conversion"].as_str().unwrap_or("none");
        println!(
            "{name}: display p3 conversion {conversion} {}",
            report["warnings"]
        );
        let bar = bar(name, conversion == "portable" || !golden_machine);
        let pairs: Vec<(u64, RgbImage, &RgbImage)> = frames
            .iter()
            .map(|(frame, golden)| {
                let path = out.join(format!("frame-{frame:06}.png"));
                let tagged = cicp(&path);
                let expected = name.starts_with("p3-").then_some([12, 13, 0, 1]);
                assert_eq!(tagged, expected, "{name} f{frame} colour tag");
                (*frame, image::open(&path).unwrap().to_rgb8(), golden)
            })
            .collect();
        let worst = compare_images(name, &pairs);
        let stray = over_two(&pairs);
        if worst > bar && stray > ties(name) {
            failures.push(format!(
                "{name} max {worst} with {stray} pixels over 2, allowed {} or {} pixels",
                bar,
                ties(name)
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
