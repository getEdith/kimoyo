#![allow(clippy::disallowed_methods)]

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn kimoyo(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let output = kimoyo(dir, &all);
    assert!(
        output.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn dimensions(path: &Path) -> (u32, u32) {
    let image = image::open(path).unwrap();
    (image.width(), image.height())
}

#[test]
fn qr_code_round_trip_through_the_binary() {
    let dir = tempfile::tempdir().unwrap();
    let data = json(
        dir.path(),
        &[
            "wifi-qr",
            "--ssid",
            "Cafe Guest",
            "--password",
            "hunter22",
            "--size",
            "400",
            "-o",
            "wifi.png",
        ],
    );
    assert_eq!(data["payload"], "WIFI:S:Cafe Guest;T:WPA;P:hunter22;;");
    assert_eq!(data["verified"], true);
    assert_eq!(data["files"][0]["path"], "wifi.png");
    assert_eq!(dimensions(&dir.path().join("wifi.png")), (400, 400));
    let scanned = json(dir.path(), &["qr-scanner", "wifi.png"]);
    assert_eq!(scanned["count"], 1);
    assert_eq!(
        scanned["results"][0]["codes"][0]["text"],
        "WIFI:S:Cafe Guest;T:WPA;P:hunter22;;"
    );
    let svg = json(
        dir.path(),
        &["qr-generator", "https://example.com", "--format", "svg"],
    );
    assert_eq!(svg["files"][0]["path"], "qr-code.svg");
    assert!(
        std::fs::read_to_string(dir.path().join("qr-code.svg"))
            .unwrap()
            .starts_with("<svg")
    );
}

#[test]
fn barcodes_report_check_digits() {
    let dir = tempfile::tempdir().unwrap();
    let ean = json(dir.path(), &["ean-barcode", "590123412345"]);
    assert_eq!(ean["data"], "5901234123457");
    assert_eq!(ean["check"], 7);
    assert_eq!(ean["files"][0]["path"], "barcode-ean13.png");
    let upc = json(dir.path(), &["upc-barcode", "03600029145", "-o", "upc.svg"]);
    assert_eq!(upc["check"], 2);
    assert_eq!(upc["format"], "svg");
    let wrong = kimoyo(dir.path(), &["ean-barcode", "5901234123450"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("expected 7"));
}

#[test]
fn invalid_arguments_exit_with_two() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["qr-generator", "hi", "--size", "10"],
        vec!["qr-generator", "--kind", "wifi"],
        vec!["placeholder-image", "--background", "not-a-color"],
        vec!["social-image-maker", "Title", "--platform", "myspace"],
        vec!["barcode-generator", "ABC", "--symbology", "ean8"],
        vec!["gradient-image", "--colors", "#fff"],
    ] {
        let output = kimoyo(dir.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
    let output = kimoyo(dir.path(), &["--json", "svg-inspector", "missing.svg"]);
    assert_eq!(output.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(error["error"].as_str().unwrap().contains("missing.svg"));
}

#[test]
fn unreadable_input_files_exit_with_three() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("broken.svg"), "<svg><g></svg>").unwrap();
    std::fs::write(dir.path().join("broken.png"), "not an image").unwrap();
    std::fs::write(dir.path().join("broken.ttf"), "not a font").unwrap();
    for args in [
        vec!["svg-inspector", "broken.svg"],
        vec!["color-extractor", "broken.png"],
        vec!["font-inspector", "broken.ttf"],
    ] {
        let output = kimoyo(dir.path(), &args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
    }
}

#[test]
fn social_images_and_mockups_have_platform_sizes() {
    let dir = tempfile::tempdir().unwrap();
    for (alias, size) in [
        ("og-image-maker", (1200, 630)),
        ("instagram-story-image", (1080, 1920)),
        ("x-header-image", (1500, 500)),
        ("youtube-thumbnail-image", (1280, 720)),
        ("linkedin-banner-image", (1584, 396)),
    ] {
        let out = format!("{alias}.png");
        let data = json(
            dir.path(),
            &[
                alias,
                "Hello from Kimoyo",
                "--subtitle",
                "Local tools",
                "-o",
                &out,
            ],
        );
        assert_eq!(
            (
                data["width"].as_u64().unwrap() as u32,
                data["height"].as_u64().unwrap() as u32
            ),
            size
        );
        assert_eq!(dimensions(&dir.path().join(&out)), size, "{alias}");
    }
    json(
        dir.path(),
        &[
            "placeholder-image",
            "--width",
            "640",
            "--height",
            "360",
            "-o",
            "shot.png",
        ],
    );
    let mock = json(
        dir.path(),
        &[
            "macos-window-frame",
            "shot.png",
            "--padding",
            "20",
            "--title",
            "Demo",
        ],
    );
    assert_eq!(mock["files"][0]["path"], "shot-macos.png");
    let (width, _) = dimensions(&dir.path().join("shot-macos.png"));
    assert_eq!(width, 680);
    let resized = json(
        dir.path(),
        &[
            "social-image-resizer",
            "shot.png",
            "--platform",
            "instagram-post",
        ],
    );
    assert_eq!(resized["files"][0]["path"], "shot-instagram-post.jpg");
    assert_eq!(
        dimensions(&dir.path().join("shot-instagram-post.jpg")),
        (1080, 1080)
    );
}

#[test]
fn icons_palettes_and_svg_tools() {
    let dir = tempfile::tempdir().unwrap();
    json(
        dir.path(),
        &[
            "gradient-image",
            "--colors",
            "#ff0000",
            "#0000ff",
            "--width",
            "64",
            "--height",
            "64",
            "-o",
            "logo.png",
        ],
    );
    let favicons = json(dir.path(), &["favicon-generator", "logo.png"]);
    assert_eq!(favicons["folder"], "logo-favicons");
    let ico = std::fs::read(dir.path().join("logo-favicons/favicon.ico")).unwrap();
    assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 3);
    assert_eq!(
        dimensions(&dir.path().join("logo-favicons/android-chrome-512x512.png")),
        (512, 512)
    );
    let text = json(dir.path(), &["text-favicon", "AB", "-o", "ab"]);
    assert_eq!(text["files"].as_array().unwrap().len(), 8);
    let palette = json(dir.path(), &["image-palette", "logo.png", "--count", "2"]);
    assert_eq!(palette["count"], 2);
    std::fs::write(
        dir.path().join("icon.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><!-- c --><rect width=\"10.00001\" height=\"10\" fill=\"#0f0\"/></svg>",
    )
    .unwrap();
    let optimized = json(dir.path(), &["svg-optimizer", "icon.svg"]);
    assert_eq!(optimized["files"][0]["path"], "icon-min.svg");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("icon-min.svg")).unwrap(),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"10\" height=\"10\" fill=\"#0f0\"/></svg>"
    );
    json(dir.path(), &["svg-to-png", "icon.svg", "--width", "100"]);
    assert_eq!(dimensions(&dir.path().join("icon.png")), (100, 100));
    let inspected = json(dir.path(), &["svg-inspector", "icon.svg"]);
    assert_eq!(inspected["colors"][0], "#00ff00");
    let blind = json(
        dir.path(),
        &[
            "image-color-blindness",
            "logo.png",
            "--type",
            "deuteranopia",
        ],
    );
    assert_eq!(blind["files"][0]["path"], "logo-deuteranopia.png");
}

#[test]
fn design_tools_accept_new_raster_formats() {
    let dir = tempfile::tempdir().unwrap();
    let source = image::RgbaImage::from_fn(30, 20, |x, y| {
        image::Rgba([(x * 8) as u8, (y * 12) as u8, 160, 255])
    });
    source.save(dir.path().join("photo.tga")).unwrap();
    let value = json(
        dir.path(),
        &[
            "profile-picture-maker",
            "photo.tga",
            "--size",
            "64",
            "-o",
            "avatar.png",
        ],
    );
    assert_eq!(value["size"], 64);
    assert_eq!(dimensions(&dir.path().join("avatar.png")), (64, 64));
    let palette = json(
        dir.path(),
        &["color-extractor", "photo.tga", "--count", "2"],
    );
    assert!(palette.to_string().contains('#'));
}
