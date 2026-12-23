use std::fs;
use std::path::{Path, PathBuf};

use exif::{In, Tag};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};
use img_parts::ImageEXIF;
use img_parts::png::{Png, PngChunk};
use serde_json::{Map, Value, json};

use super::meta::read_exif;
use crate::output::Output;
use crate::registry;
use crate::spec::{Invalid, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn bordered(width: u32, height: u32, inner: (u32, u32, u32, u32)) -> RgbaImage {
    let (x, y, w, h) = inner;
    RgbaImage::from_fn(width, height, |px, py| {
        if px >= x && px < x + w && py >= y && py < y + h {
            Rgba([200, 30, 30, 255])
        } else {
            Rgba([250, 250, 250, 255])
        }
    })
}

fn save(dir: &Path, name: &str, image: &RgbaImage) -> PathBuf {
    let path = dir.join(name);
    image.save(&path).unwrap();
    path
}

#[test]
fn trim_crops_plain_borders() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(
        dir.path(),
        "card.png",
        &bordered(200, 100, (40, 20, 80, 50)),
    );
    let out = dir.path().join("trimmed.png");
    let output = ok(
        "image-crop",
        json!({ "input": [text(&input)], "trim": true, "output": text(&out) }),
    );
    assert_eq!(output.data["trimmed"], true);
    assert_eq!(image::open(&out).unwrap().to_rgba8().dimensions(), (80, 50));

    let plain = save(
        dir.path(),
        "plain.png",
        &RgbaImage::from_pixel(60, 40, Rgba([9, 9, 9, 255])),
    );
    let out = dir.path().join("same.png");
    let output = ok(
        "image-crop",
        json!({ "input": [text(&plain)], "trim": true, "output": text(&out) }),
    );
    assert_eq!(output.data["trimmed"], false);
    assert_eq!(fs::read(&out).unwrap(), fs::read(&plain).unwrap());

    let soft = save(
        dir.path(),
        "soft.png",
        &RgbaImage::from_fn(50, 50, |x, _| {
            if x < 10 {
                Rgba([250, 250, 250, 255])
            } else {
                Rgba([240, 240, 240, 255])
            }
        }),
    );
    let output = ok(
        "image-crop",
        json!({ "input": [text(&soft)], "trim": true, "tolerance": 10, "output": text(&dir.path().join("soft-out.png")) }),
    );
    assert_eq!(output.data["trimmed"], false);

    let error = run(
        "image-crop",
        json!({ "input": [text(&input)], "trim": true, "width": 10, "height": 10 }),
    )
    .unwrap_err();
    assert!(error.downcast_ref::<Invalid>().is_some());
}

#[test]
fn trim_crops_animations_to_the_union_of_frames() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("anim.gif");
    {
        let mut encoder = GifEncoder::new(fs::File::create(&path).unwrap());
        encoder.set_repeat(Repeat::Infinite).unwrap();
        for inner in [(10, 10, 20, 20), (50, 30, 20, 20)] {
            encoder
                .encode_frame(Frame::from_parts(
                    bordered(100, 80, inner),
                    0,
                    0,
                    Delay::from_numer_denom_ms(100, 1),
                ))
                .unwrap();
        }
    }
    let out = dir.path().join("out.gif");
    let output = ok(
        "image-crop",
        json!({ "input": [text(&path)], "trim": true, "output": text(&out) }),
    );
    assert_eq!(output.data["trimmed"], true);
    assert_eq!(output.data["frames"], 2);
    assert_eq!(output.data["width"], 60);
    assert_eq!(output.data["height"], 40);
}

fn gps_png(dir: &Path) -> PathBuf {
    let jpeg = super::tests::exif_jpeg(dir, 1);
    let tiff = read_exif(&fs::read(&jpeg).unwrap()).unwrap().buf().to_vec();
    let source = dir.join("plain.png");
    RgbaImage::from_pixel(20, 10, Rgba([1, 2, 3, 255]))
        .save(&source)
        .unwrap();
    let mut png = Png::from_bytes(fs::read(&source).unwrap().into()).unwrap();
    png.set_exif(Some(tiff.into()));
    let xmp = br#"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" exif:GPSLatitude="33,51.6S" dc:format="image/png"><exif:GPSLongitude>151,12.0E</exif:GPSLongitude></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let xmp = String::from_utf8_lossy(xmp)
        .replace("\\0", "\0")
        .into_bytes();
    png.chunks_mut()
        .insert(1, PngChunk::new(*b"iTXt", xmp.into()));
    let path = dir.join("gps.png");
    fs::write(&path, png.encoder().bytes()).unwrap();
    path
}

fn has_gps(bytes: &[u8]) -> bool {
    read_exif(bytes).is_some_and(|exif| {
        exif.fields()
            .any(|field| field.tag == Tag::GPSLatitude || field.tag == Tag::GPSLongitude)
    })
}

#[test]
fn location_only_removes_just_the_gps() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = super::tests::exif_jpeg(dir.path(), 6);
    assert!(has_gps(&fs::read(&jpeg).unwrap()));
    let out = dir.path().join("clean.jpg");
    let output = ok(
        "remove-metadata",
        json!({ "input": [text(&jpeg)], "location_only": true, "output": text(&out) }),
    );
    assert_eq!(output.data["removed"], json!(["GPS location"]));
    let bytes = fs::read(&out).unwrap();
    assert!(!has_gps(&bytes));
    let exif = read_exif(&bytes).unwrap();
    assert!(exif.get_field(Tag::Make, In::PRIMARY).is_some());
    assert!(exif.get_field(Tag::Orientation, In::PRIMARY).is_some());

    let png = gps_png(dir.path());
    let out = dir.path().join("clean.png");
    ok(
        "remove-metadata",
        json!({ "input": [text(&png)], "location_only": true, "output": text(&out) }),
    );
    let bytes = fs::read(&out).unwrap();
    assert!(!has_gps(&bytes));
    assert!(read_exif(&bytes).is_some());
    let raw = String::from_utf8_lossy(&bytes);
    assert!(!raw.contains("GPSLatitude"));
    assert!(!raw.contains("GPSLongitude"));
    assert!(raw.contains("dc:format"));
    assert!(image::open(&out).is_ok());

    let again = dir.path().join("again.png");
    let output = ok(
        "remove-metadata",
        json!({ "input": [text(&out)], "location_only": true, "output": text(&again) }),
    );
    assert_eq!(output.data["removed"], json!([]));

    let error = run(
        "remove-metadata",
        json!({ "input": [text(&jpeg)], "location_only": true, "strip_icc": true }),
    )
    .unwrap_err();
    assert!(error.downcast_ref::<Invalid>().is_some());
}

#[test]
fn combine_fill_lays_out_an_even_grid_at_the_width() {
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<String> = [(300, 200), (200, 300), (400, 200)]
        .iter()
        .enumerate()
        .map(|(index, (w, h))| {
            text(&save(
                dir.path(),
                &format!("{index}.png"),
                &RgbaImage::from_pixel(*w, *h, Rgba([0, 120, 200, 255])),
            ))
        })
        .collect();
    let out = dir.path().join("grid.png");
    let output = ok(
        "image-combine",
        json!({ "input": inputs, "direction": "grid", "fill": true, "columns": 3, "width": 900, "output": text(&out) }),
    );
    let average: f64 = (1.5 + 2.0 / 3.0 + 2.0) / 3.0;
    assert_eq!(output.data["width"], 900);
    assert_eq!(output.data["height"], (300.0 / average).round() as u64);
    let grid = image::open(&out).unwrap().to_rgba8();
    assert!(
        grid.pixels()
            .all(|pixel| *pixel == Rgba([0, 120, 200, 255]))
    );

    let output = ok(
        "image-combine",
        json!({ "input": inputs, "width": 450, "output": text(&dir.path().join("row.png")) }),
    );
    assert_eq!(output.data["width"], 450);

    let error = run(
        "image-combine",
        json!({ "input": inputs, "fill": true, "output": text(&dir.path().join("x.png")) }),
    )
    .unwrap_err();
    assert!(error.downcast_ref::<Invalid>().is_some());
}

#[test]
fn upscale_enlarges_and_keeps_animation() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(dir.path(), "small.png", &bordered(50, 40, (10, 10, 20, 20)));
    let out = dir.path().join("big.png");
    let output = ok(
        "image-upscale",
        json!({ "input": [text(&input)], "scale": 2.5, "output": text(&out) }),
    );
    assert_eq!(output.data["width"], 125);
    assert_eq!(output.data["height"], 100);
    let plain = ok(
        "image-upscale",
        json!({ "input": [text(&input)], "denoise": false, "sharpen": false, "output": text(&dir.path().join("plain.png")) }),
    );
    assert_eq!(plain.data["width"], 100);

    let gif = dir.path().join("anim.gif");
    {
        let mut encoder = GifEncoder::new(fs::File::create(&gif).unwrap());
        for inner in [(5, 5, 10, 10), (20, 20, 10, 10)] {
            encoder
                .encode_frame(Frame::from_parts(
                    bordered(40, 40, inner),
                    0,
                    0,
                    Delay::from_numer_denom_ms(80, 1),
                ))
                .unwrap();
        }
    }
    let output = ok(
        "image-upscale",
        json!({ "input": [text(&gif)], "output": text(&dir.path().join("anim-big.gif")) }),
    );
    assert_eq!(output.data["frames"], 2);
    assert_eq!(output.data["width"], 80);
    assert!(super::upscale::oversized(6000, 4000, 2.0).is_none());
    assert!(super::upscale::oversized(6000, 4000, 4.0).is_some());
}

#[test]
fn convert_keeps_metadata_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = super::tests::exif_jpeg(dir.path(), 6);
    for format in ["png", "webp", "jpeg", "tiff", "heic", "avif"] {
        let out = dir.path().join(format!("kept.{format}"));
        ok(
            "image-convert",
            json!({ "input": [text(&jpeg)], "format": format, "keep_metadata": true, "output": text(&out) }),
        );
        let bytes = fs::read(&out).unwrap();
        let tiff = if matches!(format, "heic" | "avif") {
            heifer::read_metadata(&bytes).unwrap().exif.unwrap()
        } else {
            read_exif(&bytes).unwrap().buf().to_vec()
        };
        let exif = exif::Reader::new().read_raw(tiff).unwrap();
        assert!(exif.get_field(Tag::Make, In::PRIMARY).is_some(), "{format}");
        let orientation = exif
            .get_field(Tag::Orientation, In::PRIMARY)
            .and_then(|field| field.value.get_uint(0));
        assert_eq!(orientation, Some(1), "{format}");
        assert!(image::open(&out).is_ok() || matches!(format, "heic" | "avif"));
        let plain = dir.path().join(format!("plain.{format}"));
        ok(
            "image-convert",
            json!({ "input": [text(&jpeg)], "format": format, "output": text(&plain) }),
        );
        let bytes = fs::read(&plain).unwrap();
        let none = if matches!(format, "heic" | "avif") {
            heifer::read_metadata(&bytes).unwrap().exif.is_none()
        } else {
            read_exif(&bytes).is_none() || format == "tiff"
        };
        assert!(none, "{format}");
    }
}

#[test]
fn truncated_images_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = RgbaImage::from_fn(120, 90, |x, y| {
        Rgba([(x * 2) as u8, (y * 2) as u8, 90, 255])
    });
    let jpeg = dir.path().join("full.jpg");
    image::DynamicImage::ImageRgba8(source.clone())
        .to_rgb8()
        .save(&jpeg)
        .unwrap();
    let png = save(dir.path(), "full.png", &source);
    for full in [&jpeg, &png] {
        let bytes = fs::read(full).unwrap();
        let ext = full.extension().unwrap().to_string_lossy().into_owned();
        let cut = dir.path().join(format!("cut.{ext}"));
        fs::write(&cut, &bytes[..bytes.len() * 6 / 10]).unwrap();
        let error = run(
            "image-resize",
            json!({ "input": [text(&cut)], "width": 40, "output": text(&dir.path().join(format!("small-cut.{ext}"))) }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<Invalid>().is_some(), "{error:#}");
        assert!(
            error
                .to_string()
                .contains(&format!("cut.{ext} is incomplete")),
            "{error:#}"
        );
        let padded = dir.path().join(format!("padded.{ext}"));
        let mut extra = bytes.clone();
        extra.extend_from_slice(b"trailing garbage");
        fs::write(&padded, extra).unwrap();
        ok(
            "image-resize",
            json!({ "input": [text(&padded)], "width": 40, "output": text(&dir.path().join(format!("small.{ext}"))) }),
        );
    }
}

#[test]
fn palette_png_round_trips_small_images() {
    let base = [
        Rgba([255, 0, 0, 255]),
        Rgba([0, 255, 0, 255]),
        Rgba([0, 0, 255, 255]),
        Rgba([255, 255, 0, 255]),
        Rgba([0, 0, 0, 0]),
        Rgba([12, 34, 56, 255]),
        Rgba([200, 100, 50, 128]),
        Rgba([90, 90, 90, 255]),
    ];
    for (width, height) in [(1, 1), (2, 2), (3, 5), (7, 3)] {
        for colors in [2usize, 4, 16] {
            let source = RgbaImage::from_fn(width, height, |x, y| {
                let index = (x + y * width) as usize % colors.min(base.len());
                base[index]
            });
            let bytes = super::convert::quantized_png(
                &image::DynamicImage::ImageRgba8(source.clone()),
                colors,
            )
            .unwrap();
            let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
            assert_eq!(decoded, source, "{width}x{height} with {colors} colors");
        }
    }
}

#[test]
fn compress_keeps_every_gif_frame_when_resizing() {
    let dir = tempfile::tempdir().unwrap();
    let gif = dir.path().join("anim3.gif");
    {
        let mut encoder = GifEncoder::new(fs::File::create(&gif).unwrap());
        encoder.set_repeat(Repeat::Finite(2)).unwrap();
        for (index, delay) in [100u32, 500, 250].into_iter().enumerate() {
            let shade = 60 * index as u8;
            let frame = RgbaImage::from_fn(60, 40, |x, _| Rgba([shade, (x * 4) as u8, 200, 255]));
            encoder
                .encode_frame(Frame::from_parts(
                    frame,
                    0,
                    0,
                    Delay::from_numer_denom_ms(delay, 1),
                ))
                .unwrap();
        }
    }
    let out = dir.path().join("small.gif");
    ok(
        "image-compress",
        json!({ "input": [text(&gif)], "quality": 72, "colors": 256, "max_width": 30, "max_height": 30, "output": text(&out) }),
    );
    let animation = super::animation::read(&out, super::common::Format::Gif)
        .unwrap()
        .unwrap();
    assert_eq!(animation.frames.len(), 3);
    let delays: Vec<u32> = animation
        .frames
        .iter()
        .map(|frame| super::animation::delay_ms(frame.1))
        .collect();
    assert_eq!(delays, [100, 500, 250]);
    assert_eq!(animation.frames[0].0.dimensions(), (30, 20));
    assert!(matches!(animation.repeat, Repeat::Finite(2)));
}
