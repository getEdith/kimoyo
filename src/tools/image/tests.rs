use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{Field, In, Rational, Tag};
use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use img_parts::ImageEXIF;
use img_parts::jpeg::Jpeg;
use serde_json::{Map, Value, json};

use super::meta::read_exif;
use crate::output::Output;
use crate::registry;
use crate::spec::{Invalid, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = registry::find(name).unwrap();
    assert!(found.tool.name.len() > 1);
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn invalid(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert!(
        error.downcast_ref::<Invalid>().is_some(),
        "not Invalid: {error:#}"
    );
    error.to_string()
}

fn unsupported(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert_eq!(
        crate::spec::ErrorKind::of(&error),
        crate::spec::ErrorKind::Unsupported,
        "{error:#}"
    );
    error.to_string()
}

fn failed(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert_eq!(
        crate::spec::ErrorKind::of(&error),
        crate::spec::ErrorKind::Failed,
        "{error:#}"
    );
    error.to_string()
}

fn path_str(path: &Path) -> String {
    path.display().to_string()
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

fn write(dir: &Path, name: &str, image: &RgbaImage) -> PathBuf {
    let path = dir.join(name);
    let format = ImageFormat::from_path(&path).unwrap();
    if format == ImageFormat::Jpeg {
        DynamicImage::ImageRgba8(image.clone())
            .to_rgb8()
            .save_with_format(&path, format)
            .unwrap();
    } else {
        image.save_with_format(&path, format).unwrap();
    }
    path
}

fn open(path: &Path) -> RgbaImage {
    image::open(path).unwrap().to_rgba8()
}

fn written(output: &Output) -> PathBuf {
    output.files.first().cloned().unwrap()
}

pub(super) fn exif_jpeg(dir: &Path, orientation: u16) -> PathBuf {
    let path = write(dir, "plain.jpg", &gradient(40, 20));
    let fields = [
        Field {
            tag: Tag::Make,
            ifd_num: In::PRIMARY,
            value: exif::Value::Ascii(vec![b"Acme".to_vec()]),
        },
        Field {
            tag: Tag::Orientation,
            ifd_num: In::PRIMARY,
            value: exif::Value::Short(vec![orientation]),
        },
        Field {
            tag: Tag::GPSLatitudeRef,
            ifd_num: In::PRIMARY,
            value: exif::Value::Ascii(vec![b"S".to_vec()]),
        },
        Field {
            tag: Tag::GPSLatitude,
            ifd_num: In::PRIMARY,
            value: exif::Value::Rational(vec![
                Rational { num: 33, denom: 1 },
                Rational { num: 51, denom: 1 },
                Rational {
                    num: 3600,
                    denom: 100,
                },
            ]),
        },
        Field {
            tag: Tag::GPSLongitudeRef,
            ifd_num: In::PRIMARY,
            value: exif::Value::Ascii(vec![b"E".to_vec()]),
        },
        Field {
            tag: Tag::GPSLongitude,
            ifd_num: In::PRIMARY,
            value: exif::Value::Rational(vec![
                Rational { num: 151, denom: 1 },
                Rational { num: 12, denom: 1 },
                Rational { num: 0, denom: 1 },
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
    let with_exif = dir.join("exif.jpg");
    fs::write(&with_exif, jpeg.encoder().bytes()).unwrap();
    with_exif
}

#[test]
fn converts_between_formats() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = gradient(30, 20);
    source.put_pixel(0, 0, Rgba([10, 20, 30, 0]));
    let png = write(dir.path(), "in.png", &source);
    let output = ok("png-to-jpg", json!({ "input": [path_str(&png)] }));
    let jpg = written(&output);
    assert_eq!(jpg, dir.path().join("in.jpg"));
    assert_eq!(output.data["format"], "jpeg");
    let decoded = open(&jpg);
    assert_eq!(decoded.dimensions(), (30, 20));
    assert!(decoded.get_pixel(0, 0).0[..3].iter().all(|v| *v > 230));

    let webp = written(&ok("png-to-webp", json!({ "input": [path_str(&png)] })));
    assert_eq!(open(&webp), source);

    let output = ok(
        "batch-convert",
        json!({ "input": [path_str(&png), path_str(&jpg)], "format": "bmp", "output": path_str(&dir.path().join("bmps")), "max_width": 15 }),
    );
    assert_eq!(output.files.len(), 2);
    for file in &output.files {
        assert_eq!(image::open(file).unwrap().dimensions(), (15, 10));
    }
    let tiff = written(&ok(
        "image-convert",
        json!({ "input": [path_str(&png)], "format": "tiff" }),
    ));
    assert_eq!(open(&tiff), source);
    let qoi = written(&ok(
        "image-convert",
        json!({ "input": [path_str(&png)], "format": "qoi" }),
    ));
    assert_eq!(open(&qoi), source);
}

#[test]
fn compress_names_files_kept_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.jpg");
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 5)
        .encode_image(&DynamicImage::ImageRgba8(gradient(120, 80)).to_rgb8())
        .unwrap();
    fs::write(&path, &bytes).unwrap();
    let output = ok(
        "image-compress",
        json!({ "input": [path_str(&path)], "quality": 100 }),
    );
    assert_eq!(output.data["kept_original"], json!([path_str(&path)]));
    assert!(
        output.data["kept_original_note"]
            .as_str()
            .unwrap()
            .starts_with(&path_str(&path))
    );
}

#[test]
fn compresses_jpeg_and_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.jpg");
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 100)
        .encode_image(&DynamicImage::ImageRgba8(gradient(300, 200)).to_rgb8())
        .unwrap();
    fs::write(&path, &bytes).unwrap();
    let output = ok(
        "image-compress",
        json!({ "input": [path_str(&path)], "quality": 50 }),
    );
    let out = written(&output);
    assert_eq!(out, dir.path().join("big-compressed.jpg"));
    assert!(fs::metadata(&out).unwrap().len() < bytes.len() as u64);
    assert!(output.data["bytes_saved"].as_u64().unwrap() > 0);
    assert_eq!(open(&out).dimensions(), (300, 200));

    let png = write(dir.path(), "shot.png", &gradient(120, 80));
    let output = ok(
        "image-optimizer",
        json!({ "input": [path_str(&png)], "colors": 16 }),
    );
    let out = written(&output);
    let raw = fs::read(&out).unwrap();
    assert_eq!(raw[25], 3, "PNG should be indexed");
    let decoded = open(&out);
    let mut colors: Vec<[u8; 4]> = decoded.pixels().map(|p| p.0).collect();
    colors.sort_unstable();
    colors.dedup();
    assert!(colors.len() <= 16);
    assert_eq!(decoded.dimensions(), (120, 80));
}

#[test]
fn makes_multi_size_icons() {
    let dir = tempfile::tempdir().unwrap();
    let png = write(dir.path(), "logo.png", &gradient(300, 150));
    let output = ok(
        "image-to-ico",
        json!({ "input": path_str(&png), "sizes": ["16", "48", "256"] }),
    );
    let ico = fs::read(written(&output)).unwrap();
    assert_eq!(&ico[..4], &[0, 0, 1, 0]);
    assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 3);
    assert_eq!(
        image::load_from_memory(&ico).unwrap().dimensions(),
        (256, 256)
    );
    invalid(
        "image-to-ico",
        json!({ "input": path_str(&png), "sizes": ["17"] }),
    );
}

#[test]
fn reads_and_strips_exif_losslessly() {
    let dir = tempfile::tempdir().unwrap();
    let path = exif_jpeg(dir.path(), 6);
    let view = ok("exif-viewer", json!({ "input": path_str(&path) }));
    assert_eq!(view.data["gps"]["latitude"], json!(-33.86));
    assert_eq!(view.data["gps"]["longitude"], json!(151.2));
    assert_eq!(view.data["fields"]["Make"], "Acme");
    assert!(
        view.data["sensitive"]
            .as_array()
            .unwrap()
            .contains(&json!("GPS location"))
    );

    let meta = ok("image-dimensions", json!({ "input": path_str(&path) }));
    assert_eq!(meta.data["width"], 20);
    assert_eq!(meta.data["height"], 40);
    assert_eq!(meta.data["orientation"], 6);

    let output = ok("exif-remover", json!({ "input": [path_str(&path)] }));
    let clean = written(&output);
    assert_eq!(output.data["lossless"], true);
    let exif = read_exif(&fs::read(&clean).unwrap()).unwrap();
    assert_eq!(exif.fields().count(), 1);
    assert!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_none());
    assert!(exif.get_field(Tag::Make, In::PRIMARY).is_none());
    assert_eq!(
        exif.get_field(Tag::Orientation, In::PRIMARY)
            .unwrap()
            .value
            .get_uint(0),
        Some(6)
    );
    let before = image::load_from_memory(&fs::read(&path).unwrap())
        .unwrap()
        .to_rgb8();
    let after = image::load_from_memory(&fs::read(&clean).unwrap())
        .unwrap()
        .to_rgb8();
    assert_eq!(before, after);

    let output = ok(
        "remove-metadata",
        json!({ "input": [path_str(&path)], "strip_orientation": true, "output": path_str(&dir.path().join("bare.jpg")) }),
    );
    assert!(read_exif(&fs::read(written(&output)).unwrap()).is_none());
}

#[test]
fn strips_png_text_and_keeps_gif_frames() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.png");
    {
        let file = fs::File::create(&path).unwrap();
        let mut encoder = png::Encoder::new(file, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .add_text_chunk("Author".to_owned(), "Someone Private".to_owned())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[200u8; 64]).unwrap();
    }
    assert!(
        fs::read(&path)
            .unwrap()
            .windows(15)
            .any(|w| w == b"Someone Private")
    );
    let output = ok("remove-metadata", json!({ "input": [path_str(&path)] }));
    let clean = fs::read(written(&output)).unwrap();
    assert!(!clean.windows(15).any(|w| w == b"Someone Private"));
    assert_eq!(output.data["removed"], json!(["text chunks"]));
    assert_eq!(
        image::load_from_memory(&clean)
            .unwrap()
            .to_rgba8()
            .get_pixel(1, 1)
            .0,
        [200; 4]
    );

    let frames = [Rgba([255, 0, 0, 255]), Rgba([0, 0, 255, 255])];
    let mut inputs = Vec::new();
    for (index, color) in frames.iter().enumerate() {
        inputs.push(path_str(&write(
            dir.path(),
            &format!("f{index}.png"),
            &RgbaImage::from_pixel(10, 8, *color),
        )));
    }
    let gif = written(&ok(
        "gif-maker",
        json!({ "input": inputs, "delay": 250, "loops": 0 }),
    ));
    let output = ok("remove-metadata", json!({ "input": [path_str(&gif)] }));
    let frames_dir = dir.path().join("frames");
    let extracted = ok(
        "gif-frames",
        json!({ "input": path_str(&written(&output)), "output": path_str(&frames_dir) }),
    );
    assert_eq!(extracted.data["frames_total"], 2);
    assert_eq!(extracted.data["delays_ms"], json!([250, 250]));
    let second = open(&extracted.files[1]);
    let pixel = second.get_pixel(5, 4).0;
    assert!(pixel[2] > 240 && pixel[0] < 15);
}

#[test]
fn resizes_with_every_fit() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "wide.png", &gradient(200, 100));
    let p = path_str(&path);
    let size = |args: Value| {
        image::open(written(&ok("image-resize", args)))
            .unwrap()
            .dimensions()
    };
    assert_eq!(size(json!({ "input": [p], "width": 50 })), (50, 25));
    assert_eq!(size(json!({ "input": [p], "height": 50 })), (100, 50));
    assert_eq!(size(json!({ "input": [p], "percent": 150.0 })), (300, 150));
    assert_eq!(
        size(json!({ "input": [p], "width": 60, "height": 60 })),
        (60, 30)
    );
    assert_eq!(
        size(json!({ "input": [p], "width": 60, "height": 60, "fit": "cover" })),
        (60, 60)
    );
    assert_eq!(
        size(json!({ "input": [p], "width": 60, "height": 60, "fit": "stretch" })),
        (60, 60)
    );
    let padded = open(&written(&ok(
        "image-resize",
        json!({ "input": [p], "width": 60, "height": 60, "fit": "pad" }),
    )));
    assert_eq!(padded.dimensions(), (60, 60));
    assert_eq!(padded.get_pixel(0, 0).0[3], 0);
    assert_eq!(padded.get_pixel(30, 30).0[3], 255);
    assert_eq!(
        size(json!({ "input": [p], "width": 400, "no_enlarge": true })),
        (200, 100)
    );
    invalid(
        "image-resize",
        json!({ "input": [p], "width": 10, "percent": 50.0 }),
    );
    invalid("image-resize", json!({ "input": [p] }));
    invalid("batch-resize", json!({ "input": [p], "width": 0 }));
}

#[test]
fn crops_rotates_and_flips() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(80, 40);
    let path = write(dir.path(), "src.png", &source);
    let p = path_str(&path);
    let square = open(&written(&ok(
        "image-crop",
        json!({ "input": [p], "aspect": "1:1" }),
    )));
    assert_eq!(square.dimensions(), (40, 40));
    assert_eq!(square.get_pixel(0, 0), source.get_pixel(20, 0));
    let rect = open(&written(&ok(
        "batch-crop",
        json!({ "input": [p], "x": 5, "y": 6, "width": 10, "height": 7 }),
    )));
    assert_eq!(rect.dimensions(), (10, 7));
    assert_eq!(rect.get_pixel(0, 0), source.get_pixel(5, 6));
    invalid(
        "image-crop",
        json!({ "input": [p], "x": 500, "y": 0, "width": 10, "height": 10 }),
    );
    invalid("image-crop", json!({ "input": [p], "aspect": "wide" }));

    let turned = open(&written(&ok(
        "image-rotate",
        json!({ "input": [p], "angle": 90.0 }),
    )));
    assert_eq!(turned.dimensions(), (40, 80));
    assert_eq!(turned.get_pixel(39, 0), source.get_pixel(0, 0));
    let tilted = open(&written(&ok(
        "image-rotate",
        json!({ "input": [p], "angle": 45.0 }),
    )));
    let expected = (120.0 / std::f64::consts::SQRT_2).ceil() as u32;
    assert!(tilted.width().abs_diff(expected) <= 1 && tilted.height().abs_diff(expected) <= 1);
    assert_eq!(tilted.get_pixel(0, 0).0[3], 0);
    assert_eq!(
        tilted.get_pixel(tilted.width() / 2, tilted.height() / 2).0[3],
        255
    );
    let flipped = open(&written(&ok("image-flip", json!({ "input": [p] }))));
    assert_eq!(flipped.get_pixel(0, 0), source.get_pixel(79, 0));
    invalid("image-rotate", json!({ "input": [p] }));
}

#[test]
fn splits_and_frames() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(90, 60);
    let path = write(dir.path(), "grid.png", &source);
    let p = path_str(&path);
    let output = ok(
        "image-split",
        json!({ "input": p, "rows": 2, "columns": 3 }),
    );
    assert_eq!(output.files.len(), 6);
    assert!(output.files[0].starts_with(dir.path().join("grid-tiles")));
    let last = open(&output.files[5]);
    assert_eq!(last.dimensions(), (30, 30));
    assert_eq!(last.get_pixel(0, 0), source.get_pixel(60, 30));

    let bordered = open(&written(&ok(
        "image-border",
        json!({ "input": [p], "width": 5, "color": "#ff0000" }),
    )));
    assert_eq!(bordered.dimensions(), (100, 70));
    assert_eq!(bordered.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(bordered.get_pixel(5, 5), source.get_pixel(0, 0));

    let rounded = open(&written(&ok(
        "rounded-corners",
        json!({ "input": [p], "radius": 20 }),
    )));
    assert_eq!(rounded.get_pixel(0, 0).0[3], 0);
    assert_eq!(rounded.get_pixel(45, 30).0[3], 255);
    assert_eq!(rounded.get_pixel(45, 0).0[3], 255);

    let jpg = write(dir.path(), "face.jpg", &source);
    let output = ok(
        "circle-crop",
        json!({ "input": [path_str(&jpg)], "size": 50 }),
    );
    let circle = open(&written(&output));
    assert_eq!(written(&output).extension().unwrap(), "png");
    assert_eq!(circle.dimensions(), (50, 50));
    assert_eq!(circle.get_pixel(0, 0).0[3], 0);
    assert_eq!(circle.get_pixel(25, 25).0[3], 255);
}

#[test]
fn applies_filters_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(40, 30);
    let path = write(dir.path(), "f.png", &source);
    let p = path_str(&path);
    let filtered = |name: &str, extra: Value| {
        let mut args = json!({ "input": [p] });
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        open(&written(&ok(name, args)))
    };
    let gray = filtered("grayscale-image", json!({}));
    assert!(
        gray.pixels()
            .all(|px| px.0[0] == px.0[1] && px.0[1] == px.0[2])
    );
    let inverted = filtered("invert-image", json!({}));
    for (a, b) in inverted.pixels().zip(source.pixels()) {
        assert_eq!(a.0[0], 255 - b.0[0]);
        assert_eq!(a.0[3], 255);
    }
    let threshold = filtered("threshold-image", json!({ "level": 100 }));
    assert!(threshold.pixels().all(|px| px.0[0] == 0 || px.0[0] == 255));
    let poster = filtered("posterize-image", json!({ "levels": 2 }));
    assert!(
        poster
            .pixels()
            .all(|px| px.0[..3].iter().all(|v| *v == 0 || *v == 255))
    );
    let duo = filtered(
        "duotone-generator",
        json!({ "dark": "#102030", "light": "#ffffff" }),
    );
    assert_eq!(duo.get_pixel(0, 0).0, [16, 32, 48, 255]);
    let gamma = filtered("gamma-correction", json!({ "gamma": 2.0 }));
    let expected =
        (255.0 * (f32::from(source.get_pixel(20, 0).0[0]) / 255.0).powf(0.5)).round() as u8;
    assert_eq!(gamma.get_pixel(20, 0).0[0], expected);
    let hue = filtered("hue-shift", json!({ "degrees": 360.0 }));
    for (a, b) in hue.pixels().zip(source.pixels()) {
        assert!(a.0[0].abs_diff(b.0[0]) <= 1);
    }
    let grain_a = filtered("film-grain", json!({ "seed": 7 }));
    let grain_b = filtered("film-grain", json!({ "seed": 7 }));
    assert_eq!(grain_a, grain_b);
    assert_ne!(grain_a, source);
    for name in [
        "sepia-filter",
        "emboss-image",
        "edge-detection",
        "photo-to-sketch",
        "solarize-image",
        "blur-image",
        "sharpen-image",
        "vignette-effect",
        "colorize-image",
    ] {
        let out = filtered(name, json!({}));
        assert_eq!(out.dimensions(), (40, 30), "{name}");
    }
    let message = invalid("blur-image", json!({ "input": [p], "levels": 3 }));
    assert!(message.contains("radius"));
    invalid("colorize-image", json!({ "input": [p], "color": "nope" }));
}

#[test]
fn adjusts_photos() {
    let dir = tempfile::tempdir().unwrap();
    let source = RgbaImage::from_pixel(10, 10, Rgba([100, 120, 140, 255]));
    let path = write(dir.path(), "a.png", &source);
    let p = path_str(&path);
    let bright = open(&written(&ok(
        "photo-editor",
        json!({ "input": [p], "brightness": 20.0 }),
    )));
    assert!(bright.get_pixel(5, 5).0[0] > 100);
    let gray = open(&written(&ok(
        "image-adjust",
        json!({ "input": [p], "saturation": -100.0 }),
    )));
    let px = gray.get_pixel(5, 5).0;
    assert!(px[0].abs_diff(px[2]) <= 1);
    let warm = open(&written(&ok(
        "image-adjust",
        json!({ "input": [p], "temperature": 50.0 }),
    )));
    assert!(warm.get_pixel(5, 5).0[0] > 100 && warm.get_pixel(5, 5).0[2] < 140);
    invalid("image-adjust", json!({ "input": [p] }));
}

#[test]
fn pixelates_redacts_and_draws_ascii() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(64, 32);
    let path = write(dir.path(), "p.png", &source);
    let p = path_str(&path);
    let blocks = open(&written(&ok(
        "image-pixelate",
        json!({ "input": [p], "block": 8 }),
    )));
    assert_eq!(blocks.get_pixel(0, 0), blocks.get_pixel(7, 7));
    assert_ne!(blocks.get_pixel(0, 0), blocks.get_pixel(8, 0));
    let art = open(&written(&ok(
        "pixel-art-maker",
        json!({ "input": [p], "block": 4, "colors": 8 }),
    )));
    let mut colors: Vec<[u8; 4]> = art.pixels().map(|px| px.0).collect();
    colors.sort_unstable();
    colors.dedup();
    assert!(colors.len() <= 8);
    assert_eq!(art.dimensions(), (64, 32));
    let small = open(&written(&ok(
        "pixel-art",
        json!({ "input": [p], "block": 4, "small": true }),
    )));
    assert_eq!(small.dimensions(), (16, 8));
    let white = write(
        dir.path(),
        "white.png",
        &RgbaImage::from_pixel(30, 30, Rgba([255; 4])),
    );
    let half = open(&written(&ok(
        "halftone-generator",
        json!({ "input": [path_str(&white)] }),
    )));
    assert!(half.pixels().all(|px| px.0 == [255; 4]));
    let redacted = open(&written(&ok(
        "image-redact",
        json!({ "input": [p], "regions": ["4,4,10,6"], "color": "#00ff00" }),
    )));
    assert_eq!(redacted.get_pixel(4, 4).0, [0, 255, 0, 255]);
    assert_eq!(redacted.get_pixel(13, 9).0, [0, 255, 0, 255]);
    assert_eq!(redacted.get_pixel(14, 10), source.get_pixel(14, 10));
    invalid(
        "image-redact",
        json!({ "input": [p], "regions": ["1,2,3"] }),
    );
    let blurred = open(&written(&ok(
        "image-redact",
        json!({ "input": [p], "regions": ["0,0,32,16"], "style": "blur", "strength": 4 }),
    )));
    assert_eq!(blurred.get_pixel(50, 25), source.get_pixel(50, 25));

    let black = write(
        dir.path(),
        "black.png",
        &RgbaImage::from_pixel(40, 20, Rgba([0, 0, 0, 255])),
    );
    let ascii = ok(
        "image-to-ascii",
        json!({ "input": path_str(&black), "columns": 20 }),
    );
    assert_eq!(ascii.data["rows"], 5);
    assert_eq!(ascii.text.lines().count(), 5);
    assert!(ascii.text.lines().all(|line| line == "@".repeat(20)));
    let html = ok(
        "image-to-ascii",
        json!({ "input": path_str(&black), "columns": 10, "style": "html" }),
    );
    assert!(html.text.starts_with("<pre") && html.text.contains("color:#000000"));
    let shades = ok(
        "image-to-ascii",
        json!({ "input": path_str(&black), "columns": 10, "style": "blocks" }),
    );
    assert!(shades.text.contains('█'));
}

#[test]
fn draws_text_captions_and_watermarks() {
    let dir = tempfile::tempdir().unwrap();
    let source = RgbaImage::from_pixel(400, 300, Rgba([30, 90, 160, 255]));
    let path = write(dir.path(), "bg.png", &source);
    let p = path_str(&path);
    let meme = open(&written(&ok(
        "meme-generator",
        json!({ "input": p, "top": "hello", "bottom": "world" }),
    )));
    assert_eq!(meme.dimensions(), (400, 300));
    let top_white = (0..400)
        .flat_map(|x| (0..80).map(move |y| (x, y)))
        .filter(|(x, y)| meme.get_pixel(*x, *y).0 == [255, 255, 255, 255])
        .count();
    let middle_changed = (0..400)
        .filter(|x| meme.get_pixel(*x, 150) != source.get_pixel(*x, 150))
        .count();
    assert!(top_white > 200);
    assert_eq!(middle_changed, 0);
    invalid("meme-generator", json!({ "input": p }));

    let caption = open(&written(&ok(
        "add-caption",
        json!({ "input": [p], "text": "A caption" }),
    )));
    assert_eq!(caption.width(), 400);
    assert!(caption.height() > 300);
    assert_eq!(caption.get_pixel(0, 0), source.get_pixel(0, 0));
    assert_eq!(caption.get_pixel(0, caption.height() - 1).0, [255; 4]);

    let text = open(&written(&ok(
        "add-text-to-image",
        json!({ "input": [p], "text": "Hi", "size": 60, "color": "#ff0000" }),
    )));
    assert!(text.pixels().any(|px| px.0 == [255, 0, 0, 255]));
    assert_eq!(text.get_pixel(0, 0), source.get_pixel(0, 0));

    let marked = open(&written(&ok(
        "image-watermark",
        json!({ "input": [p], "text": "kimoyo", "position": "tile" }),
    )));
    let background = *source.get_pixel(0, 0);
    assert!(marked.pixels().filter(|px| **px != background).count() > 1000);
    let logo = write(
        dir.path(),
        "logo.png",
        &RgbaImage::from_pixel(50, 20, Rgba([255, 255, 0, 255])),
    );
    let marked = open(&written(&ok(
        "image-watermark",
        json!({ "input": [p], "logo": path_str(&logo), "opacity": 100.0, "scale": 25.0, "margin": 0 }),
    )));
    assert_eq!(marked.get_pixel(399, 299).0, [255, 255, 0, 255]);
    assert_eq!(marked.get_pixel(0, 0), source.get_pixel(0, 0));
    invalid(
        "image-watermark",
        json!({ "input": [p], "text": "a", "logo": path_str(&logo) }),
    );
    invalid("image-watermark", json!({ "input": [p] }));
}

#[test]
fn combines_compares_and_beautifies() {
    let dir = tempfile::tempdir().unwrap();
    let a = write(
        dir.path(),
        "a.png",
        &RgbaImage::from_pixel(30, 20, Rgba([255, 0, 0, 255])),
    );
    let b = write(
        dir.path(),
        "b.png",
        &RgbaImage::from_pixel(40, 10, Rgba([0, 0, 255, 255])),
    );
    let inputs = json!([path_str(&a), path_str(&b)]);
    let output = ok(
        "screenshot-stitch-horizontal",
        json!({ "input": inputs, "gap": 5 }),
    );
    assert_eq!(
        (
            output.data["width"].as_u64(),
            output.data["height"].as_u64()
        ),
        (Some(75), Some(20))
    );
    let wide = open(&written(&output));
    assert_eq!(wide.get_pixel(40, 0).0, [255; 4]);
    assert_eq!(wide.get_pixel(40, 5).0, [0, 0, 255, 255]);
    let tall = open(&written(&ok(
        "screenshot-stitch-vertical",
        json!({ "input": inputs }),
    )));
    assert_eq!(tall.dimensions(), (40, 30));
    let grid = ok(
        "image-combine",
        json!({ "input": [path_str(&a), path_str(&a), path_str(&a)], "direction": "grid" }),
    );
    assert_eq!(grid.data["width"], 60);
    assert_eq!(grid.data["height"], 40);

    let sheet = ok(
        "contact-sheet",
        json!({ "input": inputs, "columns": 2, "thumb": 64, "gap": 8 }),
    );
    assert_eq!(sheet.data["width"], 2 * 64 + 3 * 8);
    assert!(written(&sheet).exists());

    let same = ok(
        "image-compare",
        json!({ "input": path_str(&a), "other": path_str(&a) }),
    );
    assert_eq!(same.data["identical"], true);
    assert_eq!(same.data["psnr_db"], Value::Null);
    let mut changed = RgbaImage::from_pixel(30, 20, Rgba([255, 0, 0, 255]));
    changed.put_pixel(3, 4, Rgba([0, 0, 0, 255]));
    let c = write(dir.path(), "c.png", &changed);
    let diff = ok(
        "image-compare",
        json!({ "input": path_str(&a), "other": path_str(&c) }),
    );
    assert_eq!(diff.data["changed_pixels"], 1);
    assert_eq!(
        diff.data["changed_region"],
        json!({ "x": 3, "y": 4, "width": 1, "height": 1 })
    );
    invalid(
        "image-compare",
        json!({ "input": path_str(&a), "other": path_str(&b) }),
    );
    let resized = ok(
        "image-compare",
        json!({ "input": path_str(&a), "other": path_str(&b), "resize": true, "mode": "side-by-side" }),
    );
    assert_eq!(open(&written(&resized)).width(), 30 * 3 + 32);
    let png_diff = ok(
        "image-compare",
        json!({ "input": path_str(&a), "other": path_str(&c), "output": path_str(&dir.path().join("diff.png")) }),
    );
    let reference = open(&written(&png_diff));
    for (name, format) in [
        ("diff.qoi", "qoi"),
        ("diff.ppm", "pnm"),
        ("diff.ff", "farbfeld"),
    ] {
        let raw = ok(
            "image-compare",
            json!({ "input": path_str(&a), "other": path_str(&c), "output": path_str(&dir.path().join(name)) }),
        );
        assert_eq!(raw.data["format"], format, "{name}");
        let decoded = image::load_from_memory(&fs::read(written(&raw)).unwrap()).unwrap();
        assert_eq!(decoded.dimensions(), (30, 20));
        assert!(
            decoded.to_rgba8() == reference,
            "{name} pixels differ from the PNG"
        );
    }

    let studio = open(&written(&ok(
        "screenshot-studio",
        json!({ "input": [path_str(&a)], "padding": 10, "radius": 4, "shadow": 0 }),
    )));
    assert_eq!(studio.dimensions(), (50, 40));
    assert_eq!(studio.get_pixel(0, 0).0, [0x63, 0x66, 0xf1, 255]);
    assert_eq!(studio.get_pixel(25, 20).0, [255, 0, 0, 255]);
    let framed = open(&written(&ok(
        "screenshot-studio",
        json!({ "input": [path_str(&a)], "padding": 0, "window": true, "shadow": 0 }),
    )));
    assert_eq!(framed.width(), 30);
    assert!(framed.height() > 20);
}

#[test]
fn keys_out_backgrounds() {
    let dir = tempfile::tempdir().unwrap();
    let mut product = RgbaImage::from_pixel(60, 60, Rgba([255, 255, 255, 255]));
    for y in 15..45 {
        for x in 15..45 {
            product.put_pixel(x, y, Rgba([200, 30, 30, 255]));
        }
    }
    product.put_pixel(30, 30, Rgba([255, 255, 255, 255]));
    let path = write(dir.path(), "product.png", &product);
    let p = path_str(&path);
    let out = open(&written(&ok("remove-background", json!({ "input": [p] }))));
    assert_eq!(out.get_pixel(0, 0).0[3], 0);
    assert_eq!(out.get_pixel(20, 20).0, [200, 30, 30, 255]);
    assert_eq!(out.get_pixel(30, 30).0[3], 255);
    let global = open(&written(&ok(
        "remove-white-background",
        json!({ "input": [p] }),
    )));
    assert_eq!(global.get_pixel(30, 30).0[3], 0);
    let trimmed = open(&written(&ok(
        "remove-background",
        json!({ "input": [p], "trim": true }),
    )));
    assert_eq!(trimmed.dimensions(), (30, 30));
    let solid = write(
        dir.path(),
        "solid.png",
        &RgbaImage::from_pixel(10, 10, Rgba([9, 9, 9, 255])),
    );
    failed(
        "remove-background",
        json!({ "input": [path_str(&solid)], "color": "white", "mode": "global" }),
    );

    let mut screen = RgbaImage::from_pixel(40, 40, Rgba([0, 177, 64, 255]));
    for y in 10..30 {
        for x in 10..30 {
            screen.put_pixel(x, y, Rgba([210, 160, 140, 255]));
        }
    }
    screen.put_pixel(0, 39, Rgba([20, 110, 40, 255]));
    let green = write(dir.path(), "green.jpg", &screen);
    let keyed_path = written(&ok(
        "green-screen-remover",
        json!({ "input": [path_str(&green)] }),
    ));
    assert_eq!(keyed_path.extension().unwrap(), "png");
    let keyed = open(&keyed_path);
    assert_eq!(keyed.get_pixel(2, 2).0[3], 0);
    assert_eq!(keyed.get_pixel(20, 20).0[3], 255);
    invalid(
        "green-screen-remover",
        json!({ "input": [path_str(&green)], "color": "#00ff00" }),
    );
    invalid(
        "green-screen-remover",
        json!({ "input": [path_str(&green)], "key": "custom", "color": "#808080" }),
    );

    let mut paper = RgbImage::from_pixel(200, 100, Rgb([245, 242, 235]));
    for x in 40..160 {
        for y in 48..53 {
            paper.put_pixel(x, y, Rgb([20, 30, 90]));
        }
    }
    let scan = dir.path().join("scan.png");
    paper.save(&scan).unwrap();
    let output = ok(
        "signature-extractor",
        json!({ "input": [path_str(&scan)], "padding": 4, "color": "#000000" }),
    );
    let signature = open(&written(&output));
    assert_eq!(signature.dimensions(), (128, 13));
    assert_eq!(signature.get_pixel(0, 0).0[3], 0);
    assert_eq!(signature.get_pixel(60, 6).0, [0, 0, 0, 255]);
}

#[test]
fn makes_gifs_and_rejects_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let a = write(
        dir.path(),
        "a.png",
        &RgbaImage::from_pixel(100, 50, Rgba([255, 0, 0, 255])),
    );
    let b = write(
        dir.path(),
        "b.png",
        &RgbaImage::from_pixel(50, 50, Rgba([0, 255, 0, 255])),
    );
    let c = write(
        dir.path(),
        "c.png",
        &RgbaImage::from_pixel(100, 50, Rgba([0, 0, 255, 255])),
    );
    let output = ok(
        "gif-maker-media",
        json!({ "input": [path_str(&a), path_str(&b), path_str(&c)], "boomerang": true, "width": 40 }),
    );
    assert_eq!(output.data["frames"], 4);
    assert_eq!(
        (
            output.data["width"].as_u64(),
            output.data["height"].as_u64()
        ),
        (Some(40), Some(20))
    );
    let gif = written(&output);
    let frames = ok("gif-frames", json!({ "input": path_str(&gif), "every": 2 }));
    assert_eq!(frames.data["frames_total"], 4);
    assert_eq!(frames.files.len(), 2);
    invalid("gif-frames", json!({ "input": path_str(&a) }));

    let junk = dir.path().join("junk.png");
    fs::write(&junk, b"not an image at all").unwrap();
    unsupported(
        "image-resize",
        json!({ "input": [path_str(&junk)], "width": 10 }),
    );
    unsupported("image-metadata", json!({ "input": path_str(&junk) }));
    invalid(
        "image-resize",
        json!({ "input": [path_str(&a)], "width": 10, "output": path_str(&dir.path().join("x.xyz")) }),
    );
}

#[test]
fn every_alias_resolves() {
    for name in [
        "image-compress",
        "image-convert",
        "image-resize",
        "remove-metadata",
        "image-crop",
        "image-rotate",
        "image-metadata",
        "image-optimizer",
        "batch-images",
        "batch-resize",
        "batch-convert",
        "batch-compress",
        "image-redact",
        "image-pixelate",
        "image-split",
        "image-combine",
        "image-dimensions",
        "image-compare",
        "image-watermark",
        "image-filters",
        "image-effects",
        "grayscale-image",
        "sepia-filter",
        "invert-image",
        "duotone-generator",
        "posterize-image",
        "threshold-image",
        "emboss-image",
        "edge-detection",
        "photo-to-sketch",
        "halftone-generator",
        "pixel-art-maker",
        "colorize-image",
        "vignette-effect",
        "film-grain",
        "blur-image",
        "sharpen-image",
        "gamma-correction",
        "hue-shift",
        "solarize-image",
        "image-transform",
        "image-flip",
        "batch-rotate",
        "batch-crop",
        "image-border",
        "rounded-corners",
        "circle-crop",
        "screenshot-stitch-vertical",
        "screenshot-stitch-horizontal",
        "screenshot-studio",
        "photo-editor",
        "jpg-to-png",
        "png-to-jpg",
        "jpg-to-webp",
        "png-to-webp",
        "webp-to-jpg",
        "webp-to-png",
        "bmp-to-png",
        "gif-to-png",
        "image-to-ico",
        "gif-maker",
        "gif-maker-media",
        "gif-frames",
        "remove-background",
        "remove-white-background",
        "green-screen-remover",
        "signature-extractor",
        "meme-generator",
        "add-caption",
        "add-text-to-image",
        "image-to-ascii",
        "contact-sheet",
        "exif-viewer",
        "exif-remover",
    ] {
        assert!(registry::find(name).is_some(), "{name} is missing");
    }
}

fn avif_sample(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quad.avif"),
        &path,
    )
    .unwrap();
    path
}

fn assert_quadrants(image: &RgbaImage) {
    assert_eq!(image.dimensions(), (64, 48));
    let close = |x: u32, y: u32, want: [u8; 3]| {
        let got = image.get_pixel(x, y).0;
        assert!(
            got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 4) && got[3] == 255,
            "pixel {x},{y} is {got:?}, wanted about {want:?}"
        );
    };
    close(16, 12, [255, 0, 0]);
    close(48, 12, [0, 0, 255]);
    close(16, 36, [0, 255, 0]);
    close(48, 36, [255, 255, 255]);
}

#[test]
fn avif_decodes_through_every_loader() {
    let dir = tempfile::tempdir().unwrap();
    let avif = avif_sample(dir.path(), "quad.avif");
    assert_eq!(
        super::common::detect(&avif).unwrap(),
        super::common::Format::Avif
    );
    assert_quadrants(&super::common::load_rgba(&avif).unwrap());
    assert_quadrants(&crate::tools::design::render::load_rgba(&avif).unwrap());
    let renamed = avif_sample(dir.path(), "no-extension");
    assert_quadrants(&super::common::load_rgba(&renamed).unwrap());
}

fn after(bytes: &[u8], kind: [u8; 4]) -> usize {
    bytes.windows(4).position(|name| name == kind).unwrap() + 4
}

fn assert_fades(image: &RgbaImage, points: [(u32, u32, [u8; 4]); 4]) {
    for (x, y, want) in points {
        let got = image.get_pixel(x, y).0;
        assert!(
            got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 4),
            "pixel {x},{y} is {got:?}, wanted about {want:?}"
        );
    }
}

#[test]
fn avif_keeps_transparency_stored_at_another_depth() {
    let dir = tempfile::tempdir().unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/alpha-8-color-10.avif");
    let bytes = fs::read(fixture).unwrap();
    let source = dir.path().join("fade.avif");
    fs::write(&source, &bytes).unwrap();
    let image = super::common::load_rgba(&source).unwrap();
    assert_eq!(image.dimensions(), (64, 48));
    let corners = [
        (5, 5, [229, 127, 25, 79]),
        (58, 5, [229, 127, 25, 240]),
        (5, 42, [25, 127, 228, 79]),
        (58, 42, [25, 128, 229, 240]),
    ];
    assert_fades(&image, corners);
    let meta = ok("image-metadata", json!({ "input": path_str(&source) }));
    assert_eq!(meta.data["has_alpha"], true, "{}", meta.text);

    let mut turned = bytes;
    let turn = after(&turned, *b"irot");
    turned[turn] = 1;
    fs::write(&source, &turned).unwrap();
    let image = super::common::load_rgba(&source).unwrap();
    assert_eq!(image.dimensions(), (48, 64));
    assert_fades(&image, corners.map(|(x, y, want)| (y, 63 - x, want)));
}

#[test]
fn an_avif_box_longer_than_any_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = avif_sample(dir.path(), "quad.avif");
    let mut bytes = fs::read(&fixture).unwrap();
    bytes.extend_from_slice(b"\0\0\0\x01free");
    bytes.extend_from_slice(&[0xff; 8]);
    fs::write(&fixture, &bytes).unwrap();
    let message = unsupported(
        "remove-metadata",
        json!({ "input": [path_str(&fixture)], "output": path_str(&dir.path().join("out.avif")) }),
    );
    assert!(message.contains("runs past its parent"), "{message}");
}

#[test]
fn unreadable_avif_files_are_explained_in_english() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("broken.avif");
    for name in ["quad.avif", "alpha-8-color-10.avif"] {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut bytes = fs::read(fixture.join(name)).unwrap();
        let data = after(&bytes, *b"mdat");
        bytes[data..].fill(0xff);
        fs::write(&source, bytes).unwrap();
        let message = super::common::load_rgba(&source).unwrap_err().to_string();
        assert!(message.contains("damaged"), "{message}");
        assert!(message.is_ascii(), "{message}");
    }
}

#[test]
fn avif_aliases_convert_to_png_and_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    let avif = avif_sample(dir.path(), "quad.avif");
    let png = dir.path().join("quad.png");
    ok(
        "avif-to-png",
        json!({ "input": [path_str(&avif)], "output": path_str(&png) }),
    );
    assert_quadrants(&open(&png));
    let jpg = dir.path().join("quad.jpg");
    let output = ok(
        "avif-to-jpg",
        json!({ "input": [path_str(&avif)], "output": path_str(&jpg) }),
    );
    assert_eq!(output.data["format"], "jpeg");
    assert_eq!(image::open(&jpg).unwrap().dimensions(), (64, 48));
    let resized = ok(
        "image-resize",
        json!({ "input": [path_str(&avif)], "width": 32, "output": path_str(&dir.path().join("small.png")) }),
    );
    assert_eq!(open(&written(&resized)).dimensions(), (32, 24));
    let meta = ok("image-metadata", json!({ "input": path_str(&avif) }));
    assert!(meta.text.starts_with("AVIF 64x48"), "{}", meta.text);
    let small = dir.path().join("x.avif");
    ok(
        "image-resize",
        json!({ "input": [path_str(&avif)], "width": 32, "output": path_str(&small) }),
    );
    let reread = super::common::load_rgba(&small).unwrap();
    assert_eq!(reread.dimensions(), (32, 24));
}

#[test]
fn avif_is_recognized_by_its_brands() {
    use super::common::is_avif;
    assert!(is_avif(b"\0\0\0\x20ftypavif\0\0\0\0avifmif1miafMA1B"));
    assert!(is_avif(b"\0\0\0\x18ftypmif1\0\0\0\0mif1avif"));
    assert!(is_avif(b"\0\0\0\x14ftypavis\0\0\0\0avis"));
    assert!(!is_avif(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"));
    assert!(!is_avif(b"\x89PNG\r\n\x1a\n"));
    assert!(!is_avif(b""));
}

fn animated_gif(dir: &Path, delays: &[u32]) -> PathBuf {
    use image::codecs::gif::{GifEncoder, Repeat};
    let path = dir.join("anim.gif");
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder.set_repeat(Repeat::Infinite).unwrap();
        for (index, ms) in delays.iter().enumerate() {
            let shade = (index * 80 % 256) as u8;
            let frame = RgbaImage::from_pixel(60, 40, Rgba([shade, 255 - shade, 30, 255]));
            encoder
                .encode_frame(image::Frame::from_parts(
                    frame,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(*ms, 1),
                ))
                .unwrap();
        }
    }
    fs::write(&path, bytes).unwrap();
    path
}

fn gif_timing(path: &Path) -> (Vec<u32>, (u32, u32)) {
    use image::AnimationDecoder;
    let decoder =
        image::codecs::gif::GifDecoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()))
            .unwrap();
    let frames = decoder.into_frames().collect_frames().unwrap();
    let size = frames[0].buffer().dimensions();
    let delays = frames
        .iter()
        .map(|frame| {
            let (numer, denom) = frame.delay().numer_denom_ms();
            numer / denom
        })
        .collect();
    (delays, size)
}

#[test]
fn transforms_keep_every_gif_frame_and_delay() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated_gif(dir.path(), &[100, 200, 300]);
    let resized = ok(
        "image-resize",
        json!({ "input": [path_str(&gif)], "width": 30 }),
    );
    assert_eq!(resized.data["frames"], 3);
    assert!(resized.data.get("warnings").is_none());
    assert_eq!(
        gif_timing(&written(&resized)),
        (vec![100, 200, 300], (30, 20))
    );
    for (tool, args) in [
        ("image-rotate", json!({ "angle": 90 })),
        ("image-crop", json!({ "width": 20, "height": 10 })),
        ("image-filter", json!({ "filter": "grayscale" })),
    ] {
        let mut map = args.as_object().cloned().unwrap();
        drop(map.insert("input".to_owned(), json!([path_str(&gif)])));
        let output = ok(tool, Value::Object(map));
        assert_eq!(output.data["frames"], 3, "{tool}");
        assert_eq!(
            gif_timing(&written(&output)).0,
            vec![100, 200, 300],
            "{tool}"
        );
    }
    let converted = ok(
        "image-convert",
        json!({ "input": [path_str(&gif)], "format": "gif", "max_width": 20, "output": path_str(&dir.path().join("small.gif")) }),
    );
    assert_eq!(
        gif_timing(&written(&converted)),
        (vec![100, 200, 300], (20, 13))
    );
    let compressed = ok(
        "image-compress",
        json!({ "input": [path_str(&gif)], "max_width": 30 }),
    );
    assert_eq!(gif_timing(&written(&compressed)).0, vec![100, 200, 300]);
    let apng = ok(
        "image-resize",
        json!({ "input": [path_str(&gif)], "width": 30, "output": path_str(&dir.path().join("anim.png")) }),
    );
    let frames = ok("gif-frames", json!({ "input": path_str(&written(&apng)) }));
    assert_eq!(frames.data["delays_ms"], json!([100, 200, 300]));
}

#[test]
fn still_outputs_warn_that_only_the_first_frame_was_used() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated_gif(dir.path(), &[100, 200]);
    let jpeg = ok(
        "image-resize",
        json!({ "input": [path_str(&gif)], "width": 30, "output": path_str(&dir.path().join("still.jpg")) }),
    );
    let warning = jpeg.data["warnings"][0].as_str().unwrap();
    assert!(
        warning.contains("has 2 frames; only the first frame was used"),
        "{warning}"
    );
    let webp = ok(
        "image-convert",
        json!({ "input": [path_str(&gif)], "format": "webp", "output": path_str(&dir.path().join("still.webp")) }),
    );
    assert!(
        webp.data["warnings"][0]
            .as_str()
            .unwrap()
            .contains("WEBP output")
    );
    let ascii = ok("image-to-ascii", json!({ "input": path_str(&gif) }));
    assert_eq!(ascii.data["warnings"].as_array().unwrap().len(), 1);
    let still = write(dir.path(), "still.png", &gradient(20, 20));
    let plain = ok(
        "image-resize",
        json!({ "input": [path_str(&still)], "width": 10 }),
    );
    assert!(plain.data.get("warnings").is_none());
    assert!(plain.data.get("frames").is_none());
}

#[test]
fn gif_frames_and_gif_maker_round_trip_timing() {
    let dir = tempfile::tempdir().unwrap();
    let gif = animated_gif(dir.path(), &[100, 250, 400, 50]);
    let frames = ok(
        "gif-frames",
        json!({ "input": path_str(&gif), "output": path_str(&dir.path().join("frames")) }),
    );
    let delays = frames.data["delays_ms"].clone();
    assert_eq!(delays, json!([100, 250, 400, 50]));
    let inputs: Vec<String> = frames.files.iter().map(|path| path_str(path)).collect();
    let rebuilt = ok(
        "gif-maker",
        json!({ "input": inputs, "delays": delays, "output": path_str(&dir.path().join("rebuilt.gif")) }),
    );
    assert_eq!(rebuilt.data["duration_ms"], 800);
    assert_eq!(gif_timing(&written(&rebuilt)).0, vec![100, 250, 400, 50]);
    let every = ok(
        "gif-frames",
        json!({ "input": path_str(&gif), "every": 2, "output": path_str(&dir.path().join("half")) }),
    );
    assert_eq!(every.data["delays_ms"], json!([350, 450]));
    let message = invalid(
        "gif-maker",
        json!({ "input": inputs, "delays": [100, 200] }),
    );
    assert!(message.contains("one delay per frame"), "{message}");
}

#[test]
fn removes_exif_and_xmp_from_avif_without_reencoding() {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/exif.avif");
    let original = fs::read(&source).unwrap();
    let found = super::meta::blocks(&original, super::common::Format::Avif);
    assert!(
        found.contains(&"EXIF") && found.contains(&"XMP"),
        "{found:?}"
    );
    let target = dir.path().join("clean.avif");
    let output = ok(
        "remove-metadata",
        json!({ "input": [path_str(&source)], "output": path_str(&target) }),
    );
    assert_eq!(output.data["removed"], json!(["EXIF", "XMP"]));
    assert_eq!(output.data["lossless"], true);
    let cleaned = fs::read(&target).unwrap();
    assert_eq!(
        super::meta::blocks(&cleaned, super::common::Format::Avif),
        Vec::<&str>::new()
    );
    assert!(!cleaned.windows(8).any(|window| window == b"AuditCam"));
    assert!(original.windows(8).any(|window| window == b"AuditCam"));
    let decoded = super::common::load_rgba(&target).unwrap();
    let reference = super::common::load_rgba(&source).unwrap();
    assert_eq!(decoded.dimensions(), (32, 24));
    assert_eq!(decoded.as_raw(), reference.as_raw());
    let again = ok(
        "exif-remover",
        json!({ "input": [path_str(&target)], "output": path_str(&dir.path().join("again.avif")) }),
    );
    assert_eq!(again.data["removed"], json!([]));
    let plain = avif_sample(dir.path(), "quad.avif");
    let untouched = ok(
        "remove-metadata",
        json!({ "input": [path_str(&plain)], "output": path_str(&dir.path().join("quad-clean.avif")) }),
    );
    assert_eq!(
        fs::read(written(&untouched)).unwrap(),
        fs::read(&plain).unwrap()
    );
}

fn ink(before: &RgbaImage, after: &RgbaImage) -> (u32, u32, u32, u32) {
    let mut bounds = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in after.enumerate_pixels() {
        if pixel != before.get_pixel(x, y) {
            bounds.0 = bounds.0.min(x);
            bounds.1 = bounds.1.min(y);
            bounds.2 = bounds.2.max(x);
            bounds.3 = bounds.3.max(y);
        }
    }
    bounds
}

#[test]
fn text_watermarks_fill_the_width_they_are_given() {
    let dir = tempfile::tempdir().unwrap();
    let plain = RgbaImage::from_pixel(600, 400, Rgba([255, 255, 255, 255]));
    let source = write(dir.path(), "plain.png", &plain);
    let mark = |extra: Value| {
        let mut args = json!({
            "input": [path_str(&source)], "text": "HHHH", "text_width": 40, "color": "black",
            "opacity": 100, "margin": 16,
            "output": path_str(&dir.path().join("marked.png")),
        });
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        ink(&plain, &open(&written(&ok("image-watermark", args))))
    };
    let centered = mark(json!({ "position": "center" }));
    let width = centered.2 - centered.0 + 1;
    assert!((222..=241).contains(&width), "{centered:?}");
    assert!((centered.0 + centered.2).abs_diff(599) <= 4, "{centered:?}");
    let corner = mark(json!({ "position": "bottom-right" }));
    assert!((570..=584).contains(&corner.2), "{corner:?}");
    assert!((340..=384).contains(&corner.3), "{corner:?}");
    let turned = mark(json!({ "position": "center", "angle": 90 }));
    assert!(turned.3 - turned.1 > 215, "{turned:?}");
    let tiled = mark(json!({ "position": "tile", "text_width": 15, "tile_gap": 60 }));
    assert!(tiled.0 < 20 && tiled.2 > 560 && tiled.3 > 350, "{tiled:?}");
}

#[test]
fn memes_can_limit_size_lines_and_outline() {
    let dir = tempfile::tempdir().unwrap();
    let plain = RgbaImage::from_pixel(400, 400, Rgba([90, 90, 90, 255]));
    let source = write(dir.path(), "plain.png", &plain);
    let caption = |extra: Value| {
        let mut args = json!({
            "input": path_str(&source), "top": "one two three four five six seven eight nine",
            "output": path_str(&dir.path().join("meme.png")),
        });
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        ink(&plain, &open(&written(&ok("meme-generator", args))))
    };
    let tall = caption(json!({ "margin": 12, "stroke": 3.5 }));
    let single = caption(json!({ "margin": 12, "stroke": 3.5, "max_lines": 1 }));
    assert!(
        single.3 - single.1 < (tall.3 - tall.1) / 2,
        "{single:?} {tall:?}"
    );
    assert!(single.0 >= 10 && single.2 <= 390, "{single:?}");
}

#[test]
fn font_lists_use_the_first_installed_font() {
    use crate::tools::fonts;
    assert!(fonts::resolve("No Such Font Anywhere", false, false).is_err());
    assert!(fonts::resolve("No Such Font Anywhere, sans", false, false).is_ok());
    assert!(fonts::resolve("No Such Font Anywhere, Nor This", false, false).is_err());
}
