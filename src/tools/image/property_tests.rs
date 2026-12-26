use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ColorType, DynamicImage, ImageBuffer, ImageFormat, Luma, Rgb, Rgba, RgbaImage};
use img_parts::ImageEXIF;
use serde_json::json;

use super::edge_tests::{run_failed, run_invalid, run_ok, run_unsupported, text};
use super::meta::read_exif;

fn gradient(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 255 / width.max(2)) as u8,
            (y * 255 / height.max(2)) as u8,
            ((x * 7 + y * 13) % 256) as u8,
            255,
        ])
    })
}

fn save(dir: &Path, name: &str, image: DynamicImage) -> PathBuf {
    let path = dir.join(name);
    let format = ImageFormat::from_path(&path).unwrap();
    image.save_with_format(&path, format).unwrap();
    path
}

fn rgba(path: &Path) -> RgbaImage {
    image::open(path).unwrap().to_rgba8()
}

fn first(output: &crate::output::Output) -> PathBuf {
    output.files.first().cloned().unwrap()
}

fn close(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
}

fn dxt1_red_dds() -> Vec<u8> {
    let mut bytes = b"DDS ".to_vec();
    let mut header = [0u32; 31];
    header[0] = 124;
    header[1] = 0x1 | 0x2 | 0x4 | 0x1000 | 0x8_0000;
    header[2] = 4;
    header[3] = 4;
    header[4] = 8;
    header[18] = 32;
    header[19] = 0x4;
    header[20] = u32::from_le_bytes(*b"DXT1");
    header[26] = 0x1000;
    for value in header {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0x00, 0xF8, 0x1F, 0x00, 0, 0, 0, 0]);
    bytes
}

#[test]
fn every_new_format_works_for_metadata_convert_and_resize() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(40, 20);
    let png = save(
        dir.path(),
        "src.png",
        DynamicImage::ImageRgba8(source.clone()),
    );
    for (format, ext, label, exact) in [
        ("tga", "tga", "TGA", true),
        ("pnm", "ppm", "PNM", true),
        ("farbfeld", "ff", "FARBFELD", true),
        ("hdr", "hdr", "HDR", false),
    ] {
        let converted = run_ok(
            "image-convert",
            json!({ "input": [text(&png)], "format": format, "output": text(&dir.path().join(format!("out.{ext}"))) }),
        );
        let file = first(&converted);
        assert_eq!(file.extension().unwrap(), ext);
        let meta = run_ok("image-metadata", json!({ "input": text(&file) }));
        assert!(
            meta.text.starts_with(&format!("{label} 40x20")),
            "{format}: {}",
            meta.text
        );
        assert_eq!(meta.data["width"], 40);
        let resized = run_ok(
            "image-resize",
            json!({ "input": [text(&file)], "width": 20 }),
        );
        let small = first(&resized);
        assert_eq!(small.extension().unwrap(), ext, "{format} keeps its format");
        assert_eq!(resized.data["height"], 10);
        let back = first(&run_ok(
            "image-convert",
            json!({ "input": [text(&file)], "format": "png", "output": text(&dir.path().join(format!("back-{ext}.png"))) }),
        ));
        let decoded = rgba(&back);
        assert_eq!(decoded.dimensions(), (40, 20));
        for (x, y, pixel) in source.enumerate_pixels() {
            let got = decoded.get_pixel(x, y).0;
            if exact {
                assert_eq!(got, pixel.0, "{format} at {x},{y}");
            } else {
                let light = |level: u8| super::formats::to_linear(f32::from(level) / 255.0);
                assert!(
                    got.iter()
                        .zip(pixel.0)
                        .all(|(found, wanted)| (light(*found) - light(wanted)).abs() < 0.01),
                    "{format} at {x},{y}: {got:?} vs {pixel:?}"
                );
            }
        }
    }
    let magic = |ext: &str| fs::read(dir.path().join(format!("out.{ext}"))).unwrap();
    assert!(magic("ppm").starts_with(b"P6"));
    assert!(magic("ff").starts_with(b"farbfeld"));
    assert!(magic("hdr").starts_with(b"#?RADIANCE"));
}

#[test]
fn reads_dds_textures_but_never_writes_them() {
    let dir = tempfile::tempdir().unwrap();
    let dds = dir.path().join("texture.dds");
    fs::write(&dds, dxt1_red_dds()).unwrap();
    let meta = run_ok("image-metadata", json!({ "input": text(&dds) }));
    assert!(meta.text.starts_with("DDS 4x4"), "{}", meta.text);
    let png = first(&run_ok("dds-to-png", json!({ "input": [text(&dds)] })));
    assert_eq!(png, dir.path().join("texture.png"));
    assert!(rgba(&png).pixels().all(|pixel| pixel.0 == [255, 0, 0, 255]));
    let resized = first(&run_ok(
        "image-resize",
        json!({ "input": [text(&dds)], "width": 8 }),
    ));
    assert_eq!(resized.extension().unwrap(), "png");
    assert_eq!(rgba(&resized).dimensions(), (8, 8));
    let error = run_invalid(
        "image-resize",
        json!({ "input": [text(&dds)], "width": 8, "output": text(&dir.path().join("x.dds")) }),
    );
    assert!(error.contains("cannot write"), "{error}");
}

#[test]
fn sixteen_bit_pngs_keep_their_depth_and_values() {
    let dir = tempfile::tempdir().unwrap();
    let source: ImageBuffer<Rgb<u16>, Vec<u16>> = ImageBuffer::from_fn(8, 4, |x, y| {
        Rgb([x as u16 * 8000 + 7, y as u16 * 16000 + 3, 65_535])
    });
    let png = save(
        dir.path(),
        "deep.png",
        DynamicImage::ImageRgb16(source.clone()),
    );
    let rotated = first(&run_ok(
        "image-rotate",
        json!({ "input": [text(&png)], "angle": 180, "output": text(&dir.path().join("turned.png")) }),
    ));
    let decoded = image::open(&rotated).unwrap();
    assert_eq!(decoded.color(), ColorType::Rgb16);
    let decoded = decoded.to_rgb16();
    assert_eq!(decoded.get_pixel(0, 0), source.get_pixel(7, 3));
    assert_eq!(decoded.get_pixel(7, 3), source.get_pixel(0, 0));
}

#[test]
fn grayscale_stays_grayscale_in_jpeg_and_png() {
    let dir = tempfile::tempdir().unwrap();
    let gray = save(
        dir.path(),
        "gray.png",
        DynamicImage::ImageLuma8(ImageBuffer::from_fn(32, 16, |x, _| Luma([(x * 8) as u8]))),
    );
    let jpeg = first(&run_ok(
        "image-convert",
        json!({ "input": [text(&gray)], "format": "jpeg", "quality": 100 }),
    ));
    let decoded = image::open(&jpeg).unwrap();
    assert_eq!(decoded.color(), ColorType::L8);
    assert!(decoded.to_luma8().get_pixel(16, 8).0[0].abs_diff(128) <= 2);
    let png = first(&run_ok(
        "image-crop",
        json!({ "input": [text(&gray)], "x": 4, "y": 0, "width": 8, "height": 8, "output": text(&dir.path().join("crop.png")) }),
    ));
    let decoded = image::open(&png).unwrap();
    assert_eq!(decoded.color(), ColorType::L8);
    assert_eq!(decoded.to_luma8().get_pixel(0, 0).0[0], 32);
}

#[test]
fn transparency_becomes_the_background_in_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    let clear = save(
        dir.path(),
        "clear.png",
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 16, Rgba([0, 255, 0, 0]))),
    );
    let jpeg = first(&run_ok(
        "image-convert",
        json!({ "input": [text(&clear)], "format": "jpeg", "background": "#ff0000", "quality": 100 }),
    ));
    let pixel = rgba(&jpeg).get_pixel(8, 8).0;
    assert!(close(pixel, [255, 0, 0, 255], 3), "{pixel:?}");
}

#[test]
fn output_format_follows_the_extension() {
    let dir = tempfile::tempdir().unwrap();
    let png = save(
        dir.path(),
        "in.png",
        DynamicImage::ImageRgba8(gradient(20, 10)),
    );
    for (ext, magic) in [
        ("webp", &b"RIFF"[..]),
        ("bmp", b"BM"),
        ("qoi", b"qoif"),
        ("gif", b"GIF8"),
        ("jpg", &[0xFF, 0xD8]),
        ("tga", &[0, 0, 10]),
    ] {
        let target = dir.path().join(format!("out.{ext}"));
        run_ok(
            "image-resize",
            json!({ "input": [text(&png)], "width": 10, "output": text(&target) }),
        );
        let bytes = fs::read(&target).unwrap();
        assert!(bytes.starts_with(magic), "{ext}: {:?}", &bytes[..4]);
    }
    let error = run_invalid(
        "image-resize",
        json!({ "input": [text(&png)], "width": 10, "output": text(&dir.path().join("out.xyz")) }),
    );
    assert!(error.contains("cannot write `.xyz`"), "{error}");
}

#[test]
fn unicode_and_spaces_in_paths() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Fotos del año ✓");
    fs::create_dir_all(&folder).unwrap();
    let photo = save(
        &folder,
        "mi foto 1.png",
        DynamicImage::ImageRgba8(gradient(30, 20)),
    );
    let resized = first(&run_ok(
        "image-resize",
        json!({ "input": [text(&photo)], "width": 15 }),
    ));
    assert_eq!(resized, folder.join("mi foto 1-resized.png"));
    let out = dir.path().join("salida final ☀");
    let output = run_ok(
        "image-filter",
        json!({ "input": [text(&photo), text(&resized)], "filter": "invert", "output": text(&out) }),
    );
    assert_eq!(
        output.files,
        vec![
            out.join("mi foto 1-invert.png"),
            out.join("mi foto 1-resized-invert.png")
        ]
    );
    assert!(output.files.iter().all(|file| file.exists()));
}

#[test]
fn batches_keep_order_and_never_collide() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let first_photo = save(&a, "photo.png", DynamicImage::ImageRgba8(gradient(10, 5)));
    let second_photo = save(&b, "photo.png", DynamicImage::ImageRgba8(gradient(20, 5)));
    let out = dir.path().join("out");
    let output = run_ok(
        "image-filter",
        json!({ "input": [text(&first_photo), text(&second_photo), text(&first_photo)], "filter": "grayscale", "output": text(&out) }),
    );
    assert_eq!(
        output.files,
        vec![
            out.join("photo-grayscale.png"),
            out.join("photo-grayscale-2.png"),
            out.join("photo-grayscale-3.png")
        ]
    );
    let widths: Vec<u32> = output.files.iter().map(|file| rgba(file).width()).collect();
    assert_eq!(widths, vec![10, 20, 10]);
    assert_eq!(output.data["sizes"], json!(["10x5", "20x5", "10x5"]));

    let many: Vec<String> = (1..=24)
        .map(|width| {
            text(&save(
                dir.path(),
                &format!("w{width}.png"),
                DynamicImage::ImageRgba8(gradient(width, 3)),
            ))
        })
        .collect();
    let output = run_ok(
        "image-border",
        json!({ "input": many, "width": 1, "output": text(&dir.path().join("bordered")) }),
    );
    let expected: Vec<String> = (1..=24).map(|width| format!("{}x5", width + 2)).collect();
    assert_eq!(output.data["sizes"], json!(expected));
    for (index, file) in output.files.iter().enumerate() {
        assert_eq!(rgba(file).width(), index as u32 + 3);
    }
}

#[test]
fn a_broken_file_in_a_batch_is_named_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let good = save(
        dir.path(),
        "good.png",
        DynamicImage::ImageRgba8(gradient(10, 10)),
    );
    let broken = dir.path().join("broken.png");
    let bytes = fs::read(&good).unwrap();
    fs::write(&broken, &bytes[..20]).unwrap();
    let out = dir.path().join("out");
    let error = run_unsupported(
        "image-resize",
        json!({ "input": [text(&good), text(&broken)], "width": 5, "output": text(&out) }),
    );
    assert!(error.contains("broken.png"), "{error}");
    assert!(!out.exists() || fs::read_dir(&out).unwrap().next().is_none());
}

#[test]
fn decompression_bombs_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32fast::hash(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&100_000u32.to_be_bytes());
    header.extend_from_slice(&100_000u32.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
    chunk(b"IEND", &[]);
    let path = dir.path().join("bomb.png");
    fs::write(&path, png).unwrap();
    run_unsupported(
        "image-resize",
        json!({ "input": [text(&path)], "width": 10 }),
    );
    run_unsupported("image-to-ascii", json!({ "input": text(&path) }));
}

fn exif_photo(dir: &Path, orientation: u16) -> PathBuf {
    let path = save(
        dir,
        "plain.jpg",
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(gradient(24, 16)).to_rgb8()),
    );
    let fields = [
        exif::Field {
            tag: exif::Tag::Make,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Ascii(vec![b"Acme".to_vec()]),
        },
        exif::Field {
            tag: exif::Tag::Orientation,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Short(vec![orientation]),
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
                exif::Rational { num: 12, denom: 1 },
                exif::Rational { num: 30, denom: 1 },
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
    let mut jpeg = img_parts::jpeg::Jpeg::from_bytes(fs::read(&path).unwrap().into()).unwrap();
    jpeg.set_exif(Some(cursor.into_inner().into()));
    let tagged = dir.join(format!("tagged-{orientation}.jpg"));
    fs::write(&tagged, jpeg.encoder().bytes()).unwrap();
    tagged
}

#[test]
fn metadata_removal_leaves_no_exif_and_the_same_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let tagged = exif_photo(dir.path(), 1);
    assert!(read_exif(&fs::read(&tagged).unwrap()).is_some());
    let clean = first(&run_ok(
        "remove-metadata",
        json!({ "input": [text(&tagged)] }),
    ));
    let bytes = fs::read(&clean).unwrap();
    assert!(read_exif(&bytes).is_none());
    assert_eq!(rgba(&clean), rgba(&tagged));

    let rotated = exif_photo(dir.path(), 6);
    let output = run_ok("exif-remover", json!({ "input": [text(&rotated)] }));
    let exif = read_exif(&fs::read(first(&output)).unwrap()).unwrap();
    let tags: Vec<exif::Tag> = exif.fields().map(|field| field.tag).collect();
    assert_eq!(tags, vec![exif::Tag::Orientation]);
    let viewer = run_ok("exif-viewer", json!({ "input": text(&first(&output)) }));
    assert_eq!(viewer.data["gps"], serde_json::Value::Null);
}

#[test]
fn palettes_respect_the_color_limit() {
    let dir = tempfile::tempdir().unwrap();
    let png = save(
        dir.path(),
        "shot.png",
        DynamicImage::ImageRgba8(gradient(64, 48)),
    );
    let compressed = first(&run_ok(
        "image-compress",
        json!({ "input": [text(&png)], "colors": 8, "output": text(&dir.path().join("small.png")) }),
    ));
    let decoder = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(&compressed).unwrap(),
    ));
    let reader = decoder.read_info().unwrap();
    assert_eq!(reader.info().color_type, png::ColorType::Indexed);
    assert!(reader.info().palette.as_ref().unwrap().len() <= 8 * 3);
    let art = first(&run_ok(
        "pixel-art",
        json!({ "input": [text(&png)], "block": 4, "colors": 4, "small": true, "output": text(&dir.path().join("art.png")) }),
    ));
    let art = rgba(&art);
    assert_eq!(art.dimensions(), (16, 12));
    let mut colors: Vec<[u8; 4]> = art.pixels().map(|pixel| pixel.0).collect();
    colors.sort_unstable();
    colors.dedup();
    assert!(colors.len() <= 4, "{}", colors.len());
}

#[test]
fn redaction_and_pixelation_are_exact() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(50, 40);
    let png = save(
        dir.path(),
        "doc.png",
        DynamicImage::ImageRgba8(source.clone()),
    );
    let redacted = rgba(&first(&run_ok(
        "image-redact",
        json!({ "input": [text(&png)], "regions": ["10,5,20,10", "40,30,100,100"], "output": text(&dir.path().join("r.png")) }),
    )));
    for (x, y, pixel) in redacted.enumerate_pixels() {
        let inside = ((10..30).contains(&x) && (5..15).contains(&y)) || (x >= 40 && y >= 30);
        if inside {
            assert_eq!(pixel.0, [0, 0, 0, 255], "{x},{y}");
        } else {
            assert_eq!(pixel, source.get_pixel(x, y), "{x},{y}");
        }
    }
    run_invalid(
        "image-redact",
        json!({ "input": [text(&png)], "regions": ["60,5,10,10"] }),
    );
    let pixelated = rgba(&first(&run_ok(
        "image-pixelate",
        json!({ "input": [text(&png)], "block": 10, "output": text(&dir.path().join("p.png")) }),
    )));
    for by in 0..4 {
        for bx in 0..5 {
            let expected = pixelated.get_pixel(bx * 10, by * 10);
            for y in by * 10..by * 10 + 10 {
                for x in bx * 10..bx * 10 + 10 {
                    assert_eq!(pixelated.get_pixel(x, y), expected);
                }
            }
        }
    }
}

#[test]
fn crops_rotations_and_borders_move_pixels_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(50, 40);
    let png = save(
        dir.path(),
        "g.png",
        DynamicImage::ImageRgba8(source.clone()),
    );
    let crop = rgba(&first(&run_ok(
        "image-crop",
        json!({ "input": [text(&png)], "x": 3, "y": 2, "width": 5, "height": 4, "output": text(&dir.path().join("c.png")) }),
    )));
    assert_eq!(crop.dimensions(), (5, 4));
    assert_eq!(crop.get_pixel(4, 3), source.get_pixel(7, 5));
    let clipped = rgba(&first(&run_ok(
        "image-crop",
        json!({ "input": [text(&png)], "x": 45, "y": 0, "width": 100, "height": 10, "output": text(&dir.path().join("e.png")) }),
    )));
    assert_eq!(clipped.dimensions(), (5, 10));
    run_invalid(
        "image-crop",
        json!({ "input": [text(&png)], "x": 50, "y": 0, "width": 5, "height": 5 }),
    );
    for (angle, expected) in [
        (90.0, image::imageops::rotate90(&source)),
        (-90.0, image::imageops::rotate270(&source)),
        (180.0, image::imageops::rotate180(&source)),
    ] {
        let turned = rgba(&first(&run_ok(
            "image-rotate",
            json!({ "input": [text(&png)], "angle": angle, "output": text(&dir.path().join(format!("t{angle}.png"))) }),
        )));
        assert_eq!(turned, expected, "angle {angle}");
    }
    let framed = rgba(&first(&run_ok(
        "image-border",
        json!({ "input": [text(&png)], "width": 3, "color": "#102030", "output": text(&dir.path().join("b.png")) }),
    )));
    assert_eq!(framed.dimensions(), (56, 46));
    assert_eq!(framed.get_pixel(0, 0).0, [16, 32, 48, 255]);
    assert_eq!(framed.get_pixel(3, 3), source.get_pixel(0, 0));
    let circle = rgba(&first(&run_ok(
        "circle-crop",
        json!({ "input": [text(&png)], "output": text(&dir.path().join("o.png")) }),
    )));
    assert_eq!(circle.dimensions(), (40, 40));
    assert_eq!(circle.get_pixel(0, 0).0[3], 0);
    assert_eq!(circle.get_pixel(20, 20).0[3], 255);
}

#[test]
fn uneven_tiles_cover_the_whole_image() {
    let dir = tempfile::tempdir().unwrap();
    let png = save(
        dir.path(),
        "g.png",
        DynamicImage::ImageRgba8(gradient(10, 7)),
    );
    let output = run_ok(
        "image-split",
        json!({ "input": text(&png), "rows": 2, "columns": 3, "output": text(&dir.path().join("tiles")) }),
    );
    let sizes: Vec<(u32, u32)> = output
        .files
        .iter()
        .map(|file| rgba(file).dimensions())
        .collect();
    assert_eq!(sizes, vec![(3, 3), (3, 3), (4, 3), (3, 4), (3, 4), (4, 4)]);
    run_invalid(
        "image-split",
        json!({ "input": text(&png), "rows": 8, "columns": 2 }),
    );
}

#[test]
fn combine_aligns_and_refuses_gigantic_canvases() {
    let dir = tempfile::tempdir().unwrap();
    let wide = save(
        dir.path(),
        "wide.png",
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(10, 2, Rgba([255, 0, 0, 255]))),
    );
    let narrow = save(
        dir.path(),
        "narrow.png",
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 2, Rgba([0, 0, 255, 255]))),
    );
    let stacked = rgba(&first(&run_ok(
        "image-combine",
        json!({ "input": [text(&wide), text(&narrow)], "direction": "vertical", "align": "end", "background": "#00ff00", "output": text(&dir.path().join("s.png")) }),
    )));
    assert_eq!(stacked.dimensions(), (10, 4));
    assert_eq!(stacked.get_pixel(5, 3).0, [0, 255, 0, 255]);
    assert_eq!(stacked.get_pixel(6, 3).0, [0, 0, 255, 255]);
    let strip = save(
        dir.path(),
        "strip.png",
        DynamicImage::ImageRgba8(RgbaImage::new(40_000, 1)),
    );
    let error = run_invalid(
        "image-combine",
        json!({ "input": [text(&strip), text(&strip)] }),
    );
    assert!(error.contains("too large"), "{error}");
}

#[test]
fn compare_counts_exact_changes() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(10, 10);
    let mut changed = source.clone();
    for (x, y) in [(2, 3), (7, 3), (4, 8)] {
        let pixel = changed.get_pixel_mut(x, y);
        pixel.0[0] = pixel.0[0].wrapping_add(40);
    }
    let a = save(dir.path(), "a.png", DynamicImage::ImageRgba8(source));
    let b = save(dir.path(), "b.png", DynamicImage::ImageRgba8(changed));
    let output = run_ok(
        "image-compare",
        json!({ "input": text(&a), "other": text(&b) }),
    );
    assert_eq!(output.data["changed_pixels"], 3);
    assert_eq!(
        output.data["changed_region"],
        json!({ "x": 2, "y": 3, "width": 6, "height": 6 })
    );
    let lenient = run_ok(
        "image-compare",
        json!({ "input": text(&a), "other": text(&b), "tolerance": 255, "output": text(&dir.path().join("same.png")) }),
    );
    assert_eq!(lenient.data["identical"], true);
    let small = save(
        dir.path(),
        "small.png",
        DynamicImage::ImageRgba8(gradient(5, 5)),
    );
    run_invalid(
        "image-compare",
        json!({ "input": text(&a), "other": text(&small) }),
    );
}

#[test]
fn keying_tools_produce_exact_alpha() {
    let dir = tempfile::tempdir().unwrap();
    let product = RgbaImage::from_fn(20, 20, |x, y| {
        if (7..13).contains(&x) && (7..13).contains(&y) {
            Rgba([200, 20, 20, 255])
        } else {
            Rgba([255, 255, 255, 255])
        }
    });
    let png = save(dir.path(), "product.png", DynamicImage::ImageRgba8(product));
    let cut = rgba(&first(&run_ok(
        "remove-white-background",
        json!({ "input": [text(&png)], "trim": true, "output": text(&dir.path().join("cut.png")) }),
    )));
    assert_eq!(cut.dimensions(), (6, 6));
    assert!(cut.pixels().all(|pixel| pixel.0 == [200, 20, 20, 255]));

    let screen = RgbaImage::from_fn(20, 20, |x, _| {
        if x < 10 {
            Rgba([0, 177, 64, 255])
        } else {
            Rgba([180, 140, 120, 255])
        }
    });
    let screen = save(dir.path(), "screen.png", DynamicImage::ImageRgba8(screen));
    let keyed = rgba(&first(&run_ok(
        "green-screen-remover",
        json!({ "input": [text(&screen)], "output": text(&dir.path().join("keyed.png")) }),
    )));
    assert_eq!(keyed.get_pixel(2, 2).0[3], 0);
    assert_eq!(keyed.get_pixel(15, 2).0[3], 255);

    let paper = RgbaImage::from_fn(60, 30, |x, y| {
        if (20..30).contains(&x) && (14..16).contains(&y) {
            Rgba([10, 10, 10, 255])
        } else {
            Rgba([250, 250, 250, 255])
        }
    });
    let scan = save(dir.path(), "scan.png", DynamicImage::ImageRgba8(paper));
    let signature = rgba(&first(&run_ok(
        "signature-extractor",
        json!({ "input": [text(&scan)], "padding": 3, "output": text(&dir.path().join("sig.png")) }),
    )));
    assert_eq!(signature.dimensions(), (16, 8));
    assert_eq!(signature.get_pixel(0, 0).0[3], 0);
    assert_eq!(signature.get_pixel(5, 3).0[3], 255);
}

#[test]
fn traced_svgs_render_back_to_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let logo = RgbaImage::from_fn(64, 64, |x, y| {
        let dx = x as i32 - 32;
        let dy = y as i32 - 32;
        if dx * dx + dy * dy < 20 * 20 {
            Rgba([30, 120, 230, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    let png = save(dir.path(), "logo.png", DynamicImage::ImageRgba8(logo));
    let output = run_ok("png-to-svg", json!({ "input": text(&png) }));
    let svg_path = first(&output);
    assert_eq!(svg_path, dir.path().join("logo.svg"));
    let svg = fs::read_to_string(&svg_path).unwrap();
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).unwrap();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(64, 64).unwrap();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let center = pixmap.pixel(32, 32).unwrap();
    assert!(center.alpha() == 255 && center.blue() > 200 && center.red() < 60);
    assert_eq!(pixmap.pixel(1, 1).unwrap().alpha(), 0);

    let binary = run_ok(
        "image-to-svg",
        json!({ "input": text(&png), "mode": "binary", "threshold": 200, "output": text(&dir.path().join("b.svg")) }),
    );
    assert_eq!(binary.data["paths"], 1);
    let clear = save(
        dir.path(),
        "clear.png",
        DynamicImage::ImageRgba8(RgbaImage::new(8, 8)),
    );
    let error = run_failed("image-to-svg", json!({ "input": text(&clear) }));
    assert!(error.contains("nothing to trace"), "{error}");
}

#[test]
fn gifs_keep_delays_and_reject_stills() {
    let dir = tempfile::tempdir().unwrap();
    let a = save(
        dir.path(),
        "a.png",
        DynamicImage::ImageRgba8(gradient(40, 20)),
    );
    let b = save(
        dir.path(),
        "b.png",
        DynamicImage::ImageRgba8(gradient(20, 20)),
    );
    let output = run_ok(
        "gif-maker",
        json!({ "input": [text(&a), text(&b), text(&a)], "delay": 250, "boomerang": true }),
    );
    assert_eq!(output.data["frames"], 4);
    let gif = first(&output);
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(fs::File::open(&gif).unwrap()).unwrap();
    assert_eq!((decoder.width(), decoder.height()), (40, 20));
    let mut delays = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        delays.push(frame.delay);
    }
    assert_eq!(delays, vec![25, 25, 25, 25]);
    let frames = run_ok("gif-frames", json!({ "input": text(&gif), "every": 3 }));
    assert_eq!(frames.data["frames_total"], 4);
    assert_eq!(frames.data["frames_written"], 2);
    let error = run_invalid("gif-frames", json!({ "input": text(&a) }));
    assert!(error.contains("still PNG"), "{error}");
}

#[test]
fn ascii_art_is_exact_for_simple_input() {
    let dir = tempfile::tempdir().unwrap();
    let half = RgbaImage::from_fn(20, 10, |x, _| {
        if x < 10 {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([255, 255, 255, 255])
        }
    });
    let png = save(dir.path(), "half.png", DynamicImage::ImageRgba8(half));
    let output = run_ok(
        "image-to-ascii",
        json!({ "input": text(&png), "columns": 10 }),
    );
    assert_eq!(output.data["rows"], 3);
    for line in output.text.lines() {
        assert!(line.starts_with("@@@@") && line.len() < 8, "{line:?}");
    }
}

#[test]
fn conflicting_or_bad_settings_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let png = save(
        dir.path(),
        "g.png",
        DynamicImage::ImageRgba8(gradient(20, 20)),
    );
    run_invalid(
        "image-to-ico",
        json!({ "input": text(&png), "sizes": ["17"] }),
    );
    run_invalid(
        "image-watermark",
        json!({ "input": [text(&png)], "text": "x", "logo": text(&png) }),
    );
    run_invalid(
        "image-resize",
        json!({ "input": [text(&png)], "width": 5, "percent": 50.0 }),
    );
    run_invalid(
        "image-filter",
        json!({ "input": [text(&png)], "filter": "invert", "radius": 3.0 }),
    );
    run_invalid("image-adjust", json!({ "input": [text(&png)] }));
    run_invalid(
        "image-convert",
        json!({ "input": [text(&png)], "format": "png", "output": text(&png) }),
    );
    run_invalid(
        "image-crop",
        json!({ "input": [text(&png)], "aspect": "16:0" }),
    );
}
