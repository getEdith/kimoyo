use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::json;

use crate::tools::image::edge_tests::{run_invalid, run_ok, text};

const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 40 20"><rect width="40" height="20" fill="#ff0000"/></svg>"##;

fn save(dir: &Path, name: &str, image: RgbaImage) -> PathBuf {
    let path = dir.join(name);
    let format = ImageFormat::from_path(&path).unwrap();
    let image = DynamicImage::ImageRgba8(image);
    let image = if format == ImageFormat::Farbfeld {
        DynamicImage::ImageRgba16(image.to_rgba16())
    } else {
        image
    };
    image.save_with_format(&path, format).unwrap();
    path
}

fn run_unsupported(name: &str, args: serde_json::Value) -> String {
    let found = crate::registry::find(name).unwrap();
    let mut map = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let error = crate::spec::validate(found.tool.params, map)
        .and_then(|args| (found.tool.run)(&args))
        .unwrap_err();
    assert!(
        error.downcast_ref::<crate::spec::Unsupported>().is_some(),
        "{name}: not Unsupported: {error:#}"
    );
    error.to_string()
}

fn colorful(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([(x * 40 % 256) as u8, (y * 60 % 256) as u8, 200, 255])
    })
}

#[test]
fn svg_batches_with_duplicate_names_get_unique_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = Vec::new();
    for folder in ["a", "b dir ✓"] {
        let path = dir.path().join(folder).join("icon.svg");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, ICON).unwrap();
        inputs.push(text(&path));
    }
    let out = dir.path().join("rendered");
    let output = run_ok(
        "svg-to-png",
        json!({ "input": inputs, "width": 80, "output": text(&out) }),
    );
    assert_eq!(
        output.files,
        vec![out.join("icon.png"), out.join("icon-2.png")]
    );
    for file in &output.files {
        let image = image::open(file).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (80, 40));
        assert_eq!(image.get_pixel(40, 20).0, [255, 0, 0, 255]);
    }
}

#[test]
fn bad_svgs_and_huge_renders_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.svg");
    fs::write(&broken, "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect").unwrap();
    run_unsupported("svg-to-png", json!({ "input": [text(&broken)] }));
    run_unsupported("svg-inspector", json!({ "input": text(&broken) }));
    let icon = dir.path().join("icon.svg");
    fs::write(&icon, ICON).unwrap();
    let error = run_invalid(
        "svg-to-png",
        json!({ "input": [text(&icon)], "width": 16_384, "height": 16_384 }),
    );
    assert!(error.contains("out of range"), "{error}");
}

#[test]
fn qr_codes_round_trip_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let qr = dir.path().join("wifi.png");
    let made = run_ok(
        "qr-generator",
        json!({ "kind": "wifi", "ssid": "Café; Net", "password": "p:a,ss", "output": text(&qr) }),
    );
    let payload = made.data["payload"].as_str().unwrap().to_owned();
    assert_eq!(payload, r"WIFI:S:Café\; Net;T:WPA;P:p\:a\,ss;;");
    let read = run_ok("qr-scanner", json!({ "input": [text(&qr)] }));
    assert!(read.text.contains(&payload), "{}", read.text);
    let error = run_invalid("qr-generator", json!({ "kind": "wifi", "password": "x" }));
    assert!(error.contains("ssid"), "{error}");
}

#[test]
fn barcodes_verify_check_digits() {
    let dir = tempfile::tempdir().unwrap();
    let made = run_ok(
        "barcode-generator",
        json!({ "data": "590123412345", "symbology": "ean13", "output": text(&dir.path().join("ean.png")) }),
    );
    assert_eq!(made.data["data"], "5901234123457");
    run_invalid(
        "barcode-generator",
        json!({ "data": "5901234123450", "symbology": "ean13" }),
    );
    run_invalid(
        "barcode-generator",
        json!({ "data": "12AB", "symbology": "ean8" }),
    );
}

#[test]
fn color_blindness_is_exact_at_the_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let source = colorful(12, 8);
    let png = save(dir.path(), "chart.png", source.clone());
    let gray = run_ok(
        "color-blindness-simulator",
        json!({ "input": [text(&png)], "type": "achromatopsia", "output": text(&dir.path().join("gray.png")) }),
    );
    let gray = image::open(&gray.files[0]).unwrap().to_rgba8();
    assert!(
        gray.pixels()
            .all(|pixel| pixel.0[0] == pixel.0[1] && pixel.0[1] == pixel.0[2])
    );
    let none = run_ok(
        "color-blindness-simulator",
        json!({ "input": [text(&png)], "type": "protanopia", "severity": 0.0, "output": text(&dir.path().join("same.png")) }),
    );
    let same = image::open(&none.files[0]).unwrap().to_rgba8();
    for (a, b) in same.pixels().zip(source.pixels()) {
        assert!(a.0.iter().zip(b.0).all(|(x, y)| x.abs_diff(y) <= 1));
    }
    let out = dir.path().join("all");
    let output = run_ok(
        "color-blindness-simulator",
        json!({ "input": [text(&png), text(&png)], "type": "tritanopia", "output": text(&out) }),
    );
    assert_eq!(
        output.files,
        vec![
            out.join("chart-tritanopia.png"),
            out.join("chart-tritanopia-2.png")
        ]
    );
}

#[test]
fn design_tools_read_every_raster_format() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "photo.tga",
        "photo.ppm",
        "photo.ff",
        "photo.qoi",
        "photo.bmp",
    ] {
        let path = save(dir.path(), name, colorful(30, 20));
        let output = run_ok(
            "social-image-resizer",
            json!({ "input": text(&path), "platform": "x-post", "mode": "crop", "output": text(&dir.path().join(format!("{name}.png"))) }),
        );
        assert_eq!(output.data["width"], 1600, "{name}");
        let colors = run_ok(
            "color-extractor",
            json!({ "input": text(&path), "count": 2 }),
        );
        assert!(colors.text.contains('#'), "{name}");
    }
}

#[test]
fn tiny_inputs_still_make_full_size_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let dot = save(
        dir.path(),
        "dot.png",
        RgbaImage::from_pixel(1, 1, Rgba([10, 200, 30, 255])),
    );
    let avatar = run_ok(
        "profile-picture-maker",
        json!({ "input": text(&dot), "size": 64, "shape": "square", "output": text(&dir.path().join("a.png")) }),
    );
    let image = image::open(&avatar.files[0]).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (64, 64));
    assert_eq!(image.get_pixel(32, 32).0, [10, 200, 30, 255]);
    let placeholder = run_ok(
        "placeholder-image",
        json!({ "width": 1, "height": 1, "output": text(&dir.path().join("p.png")) }),
    );
    assert_eq!(image::open(&placeholder.files[0]).unwrap().width(), 1);
    let mockup = run_ok(
        "screenshot-mockup",
        json!({ "input": text(&dot), "output": text(&dir.path().join("m.png")) }),
    );
    assert!(mockup.files[0].exists());
}

#[test]
fn corrupt_fonts_and_images_give_clean_errors() {
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("broken.ttf");
    fs::write(&font, b"\0\x01\0\0not really a font").unwrap();
    run_unsupported("font-inspector", json!({ "input": text(&font) }));
    let photo = dir.path().join("photo.jpg");
    fs::write(&photo, [0xFF, 0xD8, 0xFF, 0xE0, 0, 16]).unwrap();
    run_unsupported("profile-picture-maker", json!({ "input": text(&photo) }));
    run_unsupported("favicon-generator", json!({ "input": text(&photo) }));
    run_unsupported("sprite-sheet-generator", json!({ "input": [text(&photo)] }));
}
