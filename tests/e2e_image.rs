use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use image::{GenericImageView, ImageFormat, Rgba, RgbaImage};
use img_parts::ImageEXIF;
use img_parts::jpeg::Jpeg;
use serde_json::Value;

fn kimoyo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .output()
        .unwrap()
}

fn json(args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let output = kimoyo(&all);
    assert!(
        output.status.success(),
        "{args:?} failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn first_file(value: &Value) -> PathBuf {
    PathBuf::from(value["files"][0]["path"].as_str().unwrap())
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn photo(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 255 / width) as u8,
            (y * 255 / height) as u8,
            ((x * y) % 256) as u8,
            255,
        ])
    });
    let path = dir.join(name);
    let format = ImageFormat::from_path(&path).unwrap();
    if format == ImageFormat::Jpeg {
        image::DynamicImage::ImageRgba8(image)
            .to_rgb8()
            .save_with_format(&path, format)
            .unwrap();
    } else {
        image.save_with_format(&path, format).unwrap();
    }
    path
}

fn gps_jpeg(dir: &Path) -> PathBuf {
    let path = photo(dir, "camera.jpg", 64, 48);
    let fields = [
        exif::Field {
            tag: exif::Tag::Model,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Ascii(vec![b"Phone 9".to_vec()]),
        },
        exif::Field {
            tag: exif::Tag::GPSLatitudeRef,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Ascii(vec![b"N".to_vec()]),
        },
        exif::Field {
            tag: exif::Tag::GPSLatitude,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Rational(vec![
                exif::Rational { num: 40, denom: 1 },
                exif::Rational { num: 30, denom: 1 },
                exif::Rational { num: 0, denom: 1 },
            ]),
        },
        exif::Field {
            tag: exif::Tag::GPSLongitudeRef,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Ascii(vec![b"W".to_vec()]),
        },
        exif::Field {
            tag: exif::Tag::GPSLongitude,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Rational(vec![
                exif::Rational { num: 74, denom: 1 },
                exif::Rational { num: 0, denom: 1 },
                exif::Rational { num: 0, denom: 1 },
            ]),
        },
    ];
    let mut writer = exif::experimental::Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut cursor = Cursor::new(Vec::new());
    writer.write(&mut cursor, false).unwrap();
    let mut jpeg = Jpeg::from_bytes(fs::read(&path).unwrap().into()).unwrap();
    jpeg.set_exif(Some(cursor.into_inner().into()));
    fs::write(&path, jpeg.encoder().bytes()).unwrap();
    path
}

#[test]
fn resizes_converts_and_reports_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = photo(dir.path(), "wide.png", 300, 200);
    let value = json(&["image-resize", s(&input), "--width", "150"]);
    let out = first_file(&value);
    assert_eq!(out, dir.path().join("wide-resized.png"));
    assert_eq!(value["width"], 150);
    assert_eq!(value["height"], 100);
    assert_eq!(value["format"], "png");
    assert_eq!(
        value["files"][0]["bytes"].as_u64().unwrap(),
        fs::metadata(&out).unwrap().len()
    );
    assert_eq!(image::open(&out).unwrap().dimensions(), (150, 100));

    let value = json(&["png-to-jpg", s(&input)]);
    let jpg = first_file(&value);
    assert_eq!(jpg.extension().unwrap(), "jpg");
    assert_eq!(
        image::ImageReader::open(&jpg)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .format(),
        Some(ImageFormat::Jpeg)
    );

    let second = photo(dir.path(), "tall.jpg", 100, 300);
    let folder = dir.path().join("small");
    let value = json(&[
        "batch-resize",
        s(&input),
        s(&second),
        "--width",
        "50",
        "-o",
        s(&folder),
    ]);
    assert_eq!(value["count"], 2);
    assert_eq!(
        image::open(folder.join("wide-resized.png"))
            .unwrap()
            .dimensions(),
        (50, 33)
    );
    assert_eq!(
        image::open(folder.join("tall-resized.jpg"))
            .unwrap()
            .dimensions(),
        (50, 150)
    );
}

#[test]
fn rejects_bad_arguments_with_exit_code_2() {
    let dir = tempfile::tempdir().unwrap();
    let input = photo(dir.path(), "a.png", 20, 20);
    let junk = dir.path().join("junk.jpg");
    fs::write(&junk, b"definitely not a jpeg").unwrap();
    for args in [
        vec!["image-resize", s(&input), "--width", "0"],
        vec!["image-resize", s(&input)],
        vec![
            "image-filter",
            s(&input),
            "--filter",
            "blur",
            "--levels",
            "3",
        ],
        vec!["image-filter", s(&input), "--filter", "sparkle"],
        vec!["image-resize", s(&junk), "--width", "10"],
        vec!["image-crop", s(&input), "--aspect", "wide"],
        vec!["image-watermark", s(&input)],
        vec!["remove-metadata", "/definitely/missing.jpg"],
    ] {
        let output = kimoyo(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
    let output = kimoyo(&["--json", "image-resize", s(&input), "--width", "0"]);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value["error"].as_str().unwrap().contains("width"));
}

#[test]
fn strips_gps_but_keeps_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = gps_jpeg(dir.path());
    let view = json(&["exif-viewer", s(&input)]);
    assert_eq!(view["has_exif"], true);
    assert_eq!(view["gps"]["latitude"].as_f64(), Some(40.5));
    assert_eq!(view["gps"]["longitude"].as_f64(), Some(-74.0));

    let value = json(&["exif-remover", s(&input)]);
    assert_eq!(value["lossless"], true);
    assert!(
        value["removed"]
            .as_array()
            .unwrap()
            .contains(&Value::from("EXIF"))
    );
    let clean = first_file(&value);
    let after = json(&["exif-viewer", s(&clean)]);
    assert_eq!(after["has_exif"], false);
    assert_eq!(
        image::open(&input).unwrap().to_rgb8(),
        image::open(&clean).unwrap().to_rgb8()
    );
    let meta = json(&["image-metadata", s(&clean)]);
    assert_eq!(meta["width"], 64);
    assert_eq!(meta["height"], 48);
    assert_eq!(meta["metadata"], serde_json::json!([]));
}

#[test]
fn filters_and_effects_produce_images() {
    let dir = tempfile::tempdir().unwrap();
    let input = photo(dir.path(), "p.png", 80, 60);
    let value = json(&["grayscale-image", s(&input)]);
    let gray = image::open(first_file(&value)).unwrap().to_rgba8();
    assert!(gray.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
    let value = json(&[
        "image-filter",
        s(&input),
        "--filter",
        "posterize",
        "--levels",
        "2",
    ]);
    let poster = image::open(first_file(&value)).unwrap().to_rgba8();
    assert!(
        poster
            .pixels()
            .all(|p| p.0[..3].iter().all(|v| *v == 0 || *v == 255))
    );
    let value = json(&[
        "image-redact",
        s(&input),
        "--regions",
        "0,0,10,10",
        "--color",
        "#123456",
    ]);
    let redacted = image::open(first_file(&value)).unwrap().to_rgba8();
    assert_eq!(redacted.get_pixel(5, 5).0, [0x12, 0x34, 0x56, 255]);
    let value = json(&[
        "meme-generator",
        s(&input),
        "--top",
        "top text",
        "--bottom",
        "bottom text",
    ]);
    assert_eq!(value["width"], 80);
    let value = json(&["circle-crop", s(&input)]);
    let circle = image::open(first_file(&value)).unwrap().to_rgba8();
    assert_eq!(circle.dimensions(), (60, 60));
    assert_eq!(circle.get_pixel(0, 0).0[3], 0);
}

#[test]
fn ascii_gif_and_combine() {
    let dir = tempfile::tempdir().unwrap();
    let a = photo(dir.path(), "a.png", 40, 20);
    let b = photo(dir.path(), "b.png", 40, 20);
    let output = kimoyo(&["image-to-ascii", s(&a), "--columns", "20"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 5);
    assert!(text.lines().all(|line| line.chars().count() <= 20));

    let value = json(&["gif-maker", s(&a), s(&b), "--delay", "100"]);
    assert_eq!(value["frames"], 2);
    let gif = first_file(&value);
    let frames = json(&["gif-frames", s(&gif)]);
    assert_eq!(frames["frames_total"], 2);
    assert_eq!(frames["delays_ms"], serde_json::json!([100, 100]));

    let value = json(&["screenshot-stitch-vertical", s(&a), s(&b), "--gap", "4"]);
    assert_eq!(value["width"], 40);
    assert_eq!(value["height"], 44);
    let sheet = json(&["contact-sheet", s(&a), s(&b), "--columns", "2"]);
    assert!(first_file(&sheet).exists());
}
