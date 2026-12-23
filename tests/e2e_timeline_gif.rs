use std::path::{Path, PathBuf};
use std::process::Command;

use image::AnimationDecoder;
use serde_json::{Value, json};

const MIN_PSNR: f64 = 24.0;

fn kimoyo(args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn gif_plan(root: &Path) -> String {
    json!({
        "version": 2,
        "canvas": {
            "width": 640, "height": 360, "fps": {"num": 30, "den": 1},
            "frames": 30, "background": "#101014"
        },
        "sources": [{"id": "screen", "path": root.join("screen.mov"), "kind": "video"}],
        "clips": [{"source": "screen", "start": 0, "end": 30}],
        "backdrop": {"padding": 6},
        "annotations": [{
            "start": 6, "end": 25,
            "position": {"x": 50, "y": 80},
            "size": {"width": 60, "height": 12},
            "text": {"content": "GIF"}
        }],
    })
    .to_string()
}

fn frames(path: &Path) -> Vec<image::RgbImage> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    image::codecs::gif::GifDecoder::new(file)
        .unwrap()
        .into_frames()
        .map(|frame| image::DynamicImage::ImageRgba8(frame.unwrap().into_buffer()).to_rgb8())
        .collect()
}

fn psnr(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let squared: f64 = a
        .as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum();
    let mse = squared / a.as_raw().len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    }
}

#[test]
fn timeline_render_cli_writes_gifs_like_studio() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/gif");
    if !root.is_dir() {
        println!(
            "skipped: {} is not here, as in a published crate",
            root.display()
        );
        return;
    }
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap())
            .unwrap();
    let plan = gif_plan(&root);
    let folder = tempfile::tempdir().unwrap();
    for golden in manifest["goldens"].as_array().unwrap() {
        let name = golden["name"].as_str().unwrap();
        let settings = &golden["settings"];
        let output = folder.path().join(format!("{name}.gif"));
        let fps = settings["fps"].to_string();
        let max_width = settings["maxWidth"].to_string();
        let mut args = vec![
            "timeline-render",
            "--plan",
            &plan,
            "--mode",
            "gif",
            "--gif-fps",
            &fps,
            "--max-width",
            &max_width,
            "--output",
            output.to_str().unwrap(),
        ];
        if settings["loop"] == json!(false) {
            args.push("--play-once");
        }
        let result = kimoyo(&args);
        assert_eq!(result["frames"], golden["frame_count"], "{name}");
        assert_eq!(result["loop_count"], golden["loop_count"], "{name}");
        assert_eq!(result["width"], golden["decoded_size"]["width"], "{name}");
        assert_eq!(result["height"], golden["decoded_size"]["height"], "{name}");
        let ours = frames(&output);
        let studio = frames(&root.join(golden["gif"].as_str().unwrap()));
        assert_eq!(ours.len(), studio.len(), "{name}");
        for (index, (mine, theirs)) in ours.iter().zip(&studio).enumerate() {
            let value = psnr(mine, theirs);
            assert!(
                value >= MIN_PSNR,
                "{name} frame {index}: PSNR {value:.2} dB"
            );
        }
    }
}
