use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};
use serde_json::{Map, Value, json};

use super::common::Format;
use crate::output::Output;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = crate::spec::validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn halves(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            Rgb([220, 30, 30])
        } else {
            Rgb([30, 30, 220])
        }
    }))
}

fn close(pixel: Rgba<u8>, wanted: [u8; 3], tolerance: u8) {
    for (found, wanted) in pixel.0.iter().zip(wanted) {
        assert!(found.abs_diff(wanted) <= tolerance, "{pixel:?} {wanted}");
    }
}

fn combine(dir: &std::path::Path, extra: Value) -> RgbaImage {
    let wide = dir.join("wide.png");
    let tall = dir.join("tall.png");
    RgbaImage::from_pixel(200, 100, Rgba([255, 0, 0, 255]))
        .save(&wide)
        .unwrap();
    RgbaImage::from_pixel(100, 200, Rgba([0, 0, 255, 255]))
        .save(&tall)
        .unwrap();
    let output = dir.join("collage.png");
    let mut args = json!({
        "input": [wide.display().to_string(), tall.display().to_string()],
        "outer_gap": true, "background": "#00ff00", "output": output.display().to_string(),
    });
    for (key, value) in extra.as_object().unwrap() {
        args[key] = value.clone();
    }
    run("image-combine", args).unwrap();
    image::open(output).unwrap().to_rgba8()
}

#[test]
fn outer_gap_rows_share_one_height_inside_the_width() {
    let dir = tempfile::tempdir().unwrap();
    let image = combine(dir.path(), json!({ "gap": 10, "width": 280 }));
    assert_eq!(image.dimensions(), (280, 120));
    for (x, y) in [(9, 60), (211, 60), (275, 60), (100, 9), (100, 111)] {
        close(*image.get_pixel(x, y), [0, 255, 0], 0);
    }
    close(*image.get_pixel(10, 10), [255, 0, 0], 1);
    close(*image.get_pixel(209, 109), [255, 0, 0], 1);
    close(*image.get_pixel(220, 10), [0, 0, 255], 1);
    close(*image.get_pixel(269, 109), [0, 0, 255], 1);
}

#[test]
fn outer_gap_columns_share_one_width() {
    let dir = tempfile::tempdir().unwrap();
    let image = combine(
        dir.path(),
        json!({ "gap": 10, "width": 120, "direction": "vertical" }),
    );
    assert_eq!(image.dimensions(), (120, 280));
    close(*image.get_pixel(60, 64), [0, 255, 0], 0);
    close(*image.get_pixel(60, 59), [255, 0, 0], 1);
    close(*image.get_pixel(60, 70), [0, 0, 255], 1);
    close(*image.get_pixel(60, 275), [0, 255, 0], 0);
}

#[test]
fn outer_gap_grid_crops_or_fits_equal_cells() {
    let dir = tempfile::tempdir().unwrap();
    let grid = json!({ "gap": 20, "width": 460, "direction": "grid", "fill": true });
    let filled = combine(dir.path(), grid.clone());
    assert_eq!(filled.dimensions(), (460, 200));
    close(*filled.get_pixel(20, 20), [255, 0, 0], 1);
    close(*filled.get_pixel(240, 179), [0, 0, 255], 1);
    close(*filled.get_pixel(230, 100), [0, 255, 0], 0);
    let mut fitted = grid;
    fitted["fill"] = json!(false);
    let fitted = combine(dir.path(), fitted);
    assert_eq!(fitted.dimensions(), (460, 200));
    close(*fitted.get_pixel(120, 30), [0, 255, 0], 0);
    close(*fitted.get_pixel(120, 100), [255, 0, 0], 1);
    close(*fitted.get_pixel(260, 100), [0, 255, 0], 0);
    close(*fitted.get_pixel(340, 30), [0, 0, 255], 1);
}

#[test]
fn outer_gap_blends_partly_covered_edges() {
    let dir = tempfile::tempdir().unwrap();
    let image = combine(
        dir.path(),
        json!({ "gap": 10, "width": 101, "direction": "grid", "fill": true }),
    );
    let edge = image.get_pixel(45, 20).0;
    assert!(edge[0] > 100 && edge[0] < 155, "{edge:?}");
    assert!(edge[1] > 100 && edge[1] < 155, "{edge:?}");
}

#[test]
fn outer_gap_needs_a_width() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    halves(40, 40).save(&path).unwrap();
    let path = path.display().to_string();
    let error = run(
        "image-combine",
        json!({ "input": [path, path], "outer_gap": true }),
    )
    .unwrap_err();
    assert!(error.to_string().contains("width"), "{error}");
}

#[test]
fn raw_extensions_are_recognized_before_the_content() {
    let head = b"II*\0\x08\0\0\0";
    let path = std::path::Path::new("photo.NEF");
    assert_eq!(super::identify(head, path), Some(Format::System));
    let path = std::path::Path::new("photo.tif");
    assert_eq!(super::identify(head, path), Some(Format::Tiff));
    assert!(!Format::System.writable());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn system_formats_are_refused_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("a.png");
    halves(40, 40).save(&source).unwrap();
    for format in ["psd", "jp2"] {
        for (tool, args) in [
            (
                "image-convert",
                json!({ "input": [source.display().to_string()], "format": format }),
            ),
            (
                "image-resize",
                json!({ "input": [source.display().to_string()], "width": 20, "output": dir.path().join(format!("a.{format}")).display().to_string() }),
            ),
        ] {
            let error = run(tool, args).unwrap_err();
            assert!(error.is::<crate::spec::Unsupported>(), "{error}");
            assert!(error.to_string().contains("only on macOS"), "{error}");
        }
    }
    let raw = dir.path().join("photo.dng");
    std::fs::write(&raw, b"II*\0\x08\0\0\0").unwrap();
    let error = run(
        "image-convert",
        json!({ "input": [raw.display().to_string()], "format": "png" }),
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("only on macOS"), "{error:#}");
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;

    const WIDTH: u32 = 1024;
    const HEIGHT: u32 = 768;

    fn rationals(values: &[(i32, i32)]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|(top, bottom)| [top.to_le_bytes(), bottom.to_le_bytes()].concat())
            .collect()
    }

    fn longs(values: &[u32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn shorts(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn synthetic_dng() -> Vec<u8> {
        let mosaic: Vec<u8> = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let red_side = x < WIDTH / 2;
                let level: u16 = match (y % 2, x % 2) {
                    (0, 0) if red_side => 14_000,
                    (1, 1) if !red_side => 14_000,
                    (0, 0) | (1, 1) => 1_500,
                    _ => 3_000,
                };
                level.to_le_bytes()
            })
            .collect();
        let matrix = rationals(&[
            (3240, 1000),
            (-1537, 1000),
            (-499, 1000),
            (-969, 1000),
            (1876, 1000),
            (42, 1000),
            (56, 1000),
            (-204, 1000),
            (1057, 1000),
        ]);
        let entries: Vec<(u16, u16, Vec<u8>)> = vec![
            (254, 4, longs(&[0])),
            (256, 4, longs(&[WIDTH])),
            (257, 4, longs(&[HEIGHT])),
            (258, 3, shorts(&[16])),
            (259, 3, shorts(&[1])),
            (262, 3, shorts(&[32_803])),
            (271, 2, b"Kimoyo\0".to_vec()),
            (272, 2, b"Synthetic\0".to_vec()),
            (273, 4, longs(&[0])),
            (274, 3, shorts(&[1])),
            (277, 3, shorts(&[1])),
            (278, 4, longs(&[HEIGHT])),
            (279, 4, longs(&[mosaic.len() as u32])),
            (282, 5, rationals(&[(72, 1)])),
            (283, 5, rationals(&[(72, 1)])),
            (284, 3, shorts(&[1])),
            (296, 3, shorts(&[2])),
            (33_421, 3, shorts(&[2, 2])),
            (33_422, 1, vec![0, 1, 1, 2]),
            (50_706, 1, vec![1, 4, 0, 0]),
            (50_707, 1, vec![1, 1, 0, 0]),
            (50_708, 2, b"Kimoyo Synthetic\0".to_vec()),
            (50_710, 1, vec![0, 1, 2]),
            (50_711, 3, shorts(&[1])),
            (50_713, 3, shorts(&[1, 1])),
            (50_714, 4, longs(&[0])),
            (50_717, 4, longs(&[16_383])),
            (50_718, 5, rationals(&[(1, 1), (1, 1)])),
            (50_719, 4, longs(&[0, 0])),
            (50_720, 4, longs(&[WIDTH, HEIGHT])),
            (50_721, 10, matrix),
            (50_728, 5, rationals(&[(1, 1), (1, 1), (1, 1)])),
            (50_778, 3, shorts(&[21])),
            (50_829, 4, longs(&[0, 0, HEIGHT, WIDTH])),
        ];
        let start = 8 + 2 + entries.len() * 12 + 4;
        let spilled: usize = entries
            .iter()
            .filter(|(_, _, data)| data.len() > 4)
            .map(|(_, _, data)| data.len().next_multiple_of(2))
            .sum();
        let mut bytes = b"II*\0\x08\0\0\0".to_vec();
        bytes.extend((entries.len() as u16).to_le_bytes());
        let mut extra: Vec<u8> = Vec::new();
        for (tag, kind, data) in &entries {
            let unit = match kind {
                3 => 2,
                4 => 4,
                5 | 10 => 8,
                _ => 1,
            };
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(((data.len() / unit) as u32).to_le_bytes());
            if *tag == 273 {
                bytes.extend(((start + spilled) as u32).to_le_bytes());
            } else if data.len() > 4 {
                bytes.extend(((start + extra.len()) as u32).to_le_bytes());
                extra.extend(data);
                extra.resize(extra.len().next_multiple_of(2), 0);
            } else {
                let mut inline = data.clone();
                inline.resize(4, 0);
                bytes.extend(inline);
            }
        }
        bytes.extend([0; 4]);
        bytes.extend(extra);
        bytes.extend(mosaic);
        bytes
    }

    #[test]
    fn camera_raw_converts_and_reports_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("photo.dng");
        std::fs::write(&raw, synthetic_dng()).unwrap();
        let output = dir.path().join("photo.png");
        run(
            "image-convert",
            json!({ "input": [raw.display().to_string()], "format": "png", "output": output.display().to_string() }),
        )
        .unwrap();
        let image = image::open(output).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (WIDTH, HEIGHT));
        let left = image.get_pixel(WIDTH / 4, HEIGHT / 2).0;
        let right = image.get_pixel(WIDTH * 3 / 4, HEIGHT / 2).0;
        assert!(left[0] > left[2] + 60, "{left:?}");
        assert!(right[2] > right[0] + 60, "{right:?}");
        let meta = run(
            "image-metadata",
            json!({ "input": raw.display().to_string() }),
        )
        .unwrap();
        assert_eq!(meta.data["width"], WIDTH);
        assert_eq!(meta.data["height"], HEIGHT);
    }

    #[test]
    fn psd_and_jpeg_2000_are_written_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.png");
        halves(120, 80).save(&source).unwrap();
        for (format, signature) in [
            ("psd", b"8BPS".as_slice()),
            ("jp2", b"\0\0\0\x0cjP  ".as_slice()),
        ] {
            let target = dir.path().join(format!("a.{format}"));
            run(
                "image-convert",
                json!({ "input": [source.display().to_string()], "format": format, "output": target.display().to_string() }),
            )
            .unwrap();
            assert!(std::fs::read(&target).unwrap().starts_with(signature));
            let back = super::super::load(&target).unwrap().to_rgba8();
            assert_eq!(back.dimensions(), (120, 80));
            close(*back.get_pixel(20, 40), [220, 30, 30], 6);
            close(*back.get_pixel(100, 40), [30, 30, 220], 6);
        }
    }

    #[test]
    fn jpeg_2000_quality_changes_the_size() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("noise.png");
        RgbImage::from_fn(256, 256, |x, y| {
            let value = (x * 37 + y * 91 + x * y) as u8;
            Rgb([value, value.wrapping_mul(3), value.wrapping_add(80)])
        })
        .save(&source)
        .unwrap();
        let size = |quality: u8| {
            let target = dir.path().join(format!("q{quality}.jp2"));
            run(
                "image-convert",
                json!({ "input": [source.display().to_string()], "format": "jp2", "quality": quality, "output": target.display().to_string() }),
            )
            .unwrap();
            std::fs::metadata(target).unwrap().len()
        };
        assert!(size(20) < size(90));
    }

    #[test]
    fn psd_keeps_transparency() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("clear.png");
        RgbaImage::from_fn(60, 60, |x, _| {
            Rgba([200, 40, 40, if x < 30 { 0 } else { 255 }])
        })
        .save(&source)
        .unwrap();
        let target = dir.path().join("clear.psd");
        run(
            "image-convert",
            json!({ "input": [source.display().to_string()], "format": "psd", "output": target.display().to_string() }),
        )
        .unwrap();
        let back = super::super::load(&target).unwrap().to_rgba8();
        assert_eq!(back.get_pixel(5, 30).0[3], 0);
        assert_eq!(back.get_pixel(50, 30).0[3], 255);
    }

    #[test]
    fn psd_keeps_the_color_of_translucent_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("soft.png");
        let target = dir.path().join("soft.psd");
        for color in [[100, 80, 160], [230, 240, 235]] {
            let soft = RgbaImage::from_fn(60, 20, |x, _| {
                let [red, green, blue] = color;
                Rgba([red, green, blue, if x < 30 { 80 } else { 200 }])
            });
            soft.save(&source).unwrap();
            run(
                "image-convert",
                json!({ "input": [source.display().to_string()], "format": "psd", "output": target.display().to_string(), "overwrite": true }),
            )
            .unwrap();
            assert_eq!(super::super::load(&target).unwrap().to_rgba8(), soft);
        }
    }

    #[test]
    fn camera_data_survives_jpeg_2000_and_psd() {
        let dir = tempfile::tempdir().unwrap();
        let jpeg = crate::tools::image::tests::exif_jpeg(dir.path(), 6);
        for format in ["jp2", "psd"] {
            let middle = dir.path().join(format!("kept.{format}"));
            let back = dir.path().join(format!("back-{format}.jpg"));
            for (input, output, format) in [(&jpeg, &middle, format), (&middle, &back, "jpeg")] {
                run(
                    "image-convert",
                    json!({ "input": [input.display().to_string()], "format": format, "keep_metadata": true, "output": output.display().to_string() }),
                )
                .unwrap();
            }
            let exif = crate::tools::image::meta::read_exif(&std::fs::read(&back).unwrap())
                .unwrap_or_else(|| panic!("{format} lost its camera data"));
            assert!(exif.fields().count() > 1, "{format}");
            let orientation = exif
                .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                .and_then(|field| field.value.get_uint(0));
            assert!(matches!(orientation, None | Some(1)), "{format}");
        }
    }
}

fn tag(bytes: &[u8], tag: exif::Tag) -> Option<u32> {
    super::meta::read_exif(bytes)?
        .get_field(tag, exif::In::PRIMARY)?
        .value
        .get_uint(0)
}

#[test]
fn tiff_is_written_with_lzw_and_keeps_every_pixel() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.png");
    let pixels = RgbaImage::from_fn(97, 61, |x, y| {
        Rgba([
            (x * 2) as u8,
            (y * 4) as u8,
            (x * y % 256) as u8,
            if x > 50 { 255 } else { 120 },
        ])
    });
    pixels.save(&source).unwrap();
    let photo = super::tests::exif_jpeg(dir.path(), 1);
    for (input, keep) in [(&source, false), (&photo, false), (&photo, true)] {
        let output = dir.path().join(format!("out-{keep}.tiff"));
        run(
            "image-convert",
            json!({
                "input": [input.display().to_string()], "format": "tiff", "keep_metadata": keep,
                "output": output.display().to_string(),
            }),
        )
        .unwrap();
        let bytes = std::fs::read(&output).unwrap();
        assert_eq!(tag(&bytes, exif::Tag::Compression), Some(5));
        assert_eq!(
            super::common::load_rgba(&output).unwrap(),
            super::common::load_rgba(input).unwrap()
        );
        std::fs::remove_file(&output).unwrap();
    }
}

#[test]
fn deep_tiff_keeps_every_bit_with_and_without_camera_data() {
    let dir = tempfile::tempdir().unwrap();
    let camera = std::fs::read(super::tests::exif_jpeg(dir.path(), 1)).unwrap();
    let camera = super::carry::Carried {
        exif: super::meta::read_exif(&camera).map(|exif| exif.buf().to_vec()),
        ..super::carry::Carried::default()
    };
    let deep = image::ImageBuffer::from_fn(41, 23, |x, y| {
        Rgba([
            x as u16 * 1_500,
            y as u16 * 2_801,
            40_001,
            65_535 - x as u16,
        ])
    });
    let clear = DynamicImage::ImageRgba16(deep);
    let solid = DynamicImage::ImageRgb16(clear.to_rgb16());
    for image in [&clear, &solid] {
        for carried in [&super::carry::Carried::default(), &camera] {
            let bytes = super::carry::tiff(image, carried, None).unwrap();
            assert_eq!(tag(&bytes, exif::Tag::Compression), Some(5));
            assert_eq!(tag(&bytes, exif::Tag::BitsPerSample), Some(16));
            let back = super::common::decode_bytes(&bytes, Format::Tiff).unwrap();
            assert_eq!(&back, image);
        }
    }
}

#[test]
fn removing_tiff_metadata_keeps_the_picture_upright() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sideways.tiff");
    let jpeg = super::tests::exif_jpeg(dir.path(), 6);
    let image = image::open(&jpeg).unwrap();
    let carried = super::carry::Carried {
        exif: super::meta::read_exif(&std::fs::read(&jpeg).unwrap())
            .map(|exif| exif.buf().to_vec()),
        ..super::carry::Carried::default()
    };
    let bytes = super::carry::apply(Vec::new(), &image, Format::Tiff, 90, &carried).unwrap();
    std::fs::write(&source, bytes).unwrap();
    let before = super::common::load_rgba(&source).unwrap();
    let output = dir.path().join("clean.tiff");
    run(
        "remove-metadata",
        json!({ "input": [source.display().to_string()], "output": output.display().to_string() }),
    )
    .unwrap();
    assert_eq!(super::common::load_rgba(&output).unwrap(), before);
}

#[test]
fn rewriting_tools_take_quality_and_keep_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let source = super::tests::exif_jpeg(dir.path(), 6);
    let input = json!([source.display().to_string()]);
    for (name, extra) in [
        ("image-resize", json!({ "percent": 50 })),
        ("image-crop", json!({ "aspect": "1:1" })),
        ("image-rotate", json!({ "angle": 90 })),
        ("image-border", json!({})),
        ("image-adjust", json!({ "brightness": 10 })),
        ("image-watermark", json!({ "text": "sample" })),
        ("image-upscale", json!({})),
        ("image-compress", json!({ "allow_larger": true })),
    ] {
        let write = |quality: u8, keep: bool| {
            let output = dir.path().join(format!("{name}-{quality}-{keep}.jpg"));
            let mut args = extra.clone();
            args["input"] = input.clone();
            args["quality"] = json!(quality);
            args["keep_metadata"] = json!(keep);
            args["output"] = json!(output.display().to_string());
            run(name, args).unwrap();
            std::fs::read(output).unwrap()
        };
        let kept = write(90, true);
        assert_eq!(tag(&kept, exif::Tag::Orientation), Some(1), "{name}");
        assert!(
            super::meta::read_exif(&kept)
                .unwrap()
                .get_field(exif::Tag::Make, exif::In::PRIMARY)
                .is_some(),
            "{name}"
        );
        let plain = write(90, false);
        assert!(super::meta::read_exif(&plain).is_none(), "{name}");
        assert!(write(20, false).len() < plain.len(), "{name}");
    }
}

fn loop_block(path: &std::path::Path) -> Option<u16> {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes
        .windows(11)
        .position(|window| window == b"NETSCAPE2.0")?;
    Some(u16::from_le_bytes([bytes[at + 13], bytes[at + 14]]))
}

#[test]
fn gifs_play_as_often_as_asked() {
    let dir = tempfile::tempdir().unwrap();
    let frame = dir.path().join("frame.png");
    RgbaImage::from_pixel(20, 10, Rgba([10, 200, 30, 255]))
        .save(&frame)
        .unwrap();
    let frame = frame.display().to_string();
    for (loops, block) in [(0, Some(0)), (1, None), (3, Some(2))] {
        let gif = dir.path().join(format!("{loops}.gif"));
        run(
            "gif-maker",
            json!({ "input": [frame, frame], "loops": loops, "output": gif.display().to_string() }),
        )
        .unwrap();
        assert_eq!(loop_block(&gif), block, "{loops}");
        let animated = dir.path().join(format!("{loops}.png"));
        run(
            "image-convert",
            json!({ "input": [gif.display().to_string()], "format": "png", "output": animated.display().to_string() }),
        )
        .unwrap();
        let reader = png::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(&animated).unwrap(),
        ))
        .read_info()
        .unwrap();
        assert_eq!(
            reader.info().animation_control().unwrap().num_plays,
            loops,
            "{loops}"
        );
    }
}

#[test]
fn radiance_pictures_hold_linear_light() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("grey.png");
    RgbaImage::from_pixel(8, 8, Rgba([188, 128, 40, 255]))
        .save(&source)
        .unwrap();
    let radiance = dir.path().join("grey.hdr");
    run(
        "image-convert",
        json!({ "input": [source.display().to_string()], "format": "hdr", "output": radiance.display().to_string() }),
    )
    .unwrap();
    let stored = image::open(&radiance).unwrap().to_rgb32f();
    assert!((stored.get_pixel(3, 3).0[0] - 0.5).abs() < 0.01);
    let read = super::common::load_rgba(&radiance).unwrap();
    for (found, expected) in read.get_pixel(3, 3).0.iter().zip([188_u8, 128, 40, 255]) {
        assert!(found.abs_diff(expected) <= 2, "{found} {expected}");
    }
}

#[test]
fn print_resolution_is_written_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let source = super::tests::exif_jpeg(dir.path(), 1);
    for format in ["png", "jpeg", "tiff"] {
        for keep in [true, false] {
            let output = dir.path().join(format!("{keep}.{format}"));
            run(
                "image-convert",
                json!({
                    "input": [source.display().to_string()], "format": format, "dpi": 300,
                    "keep_metadata": keep, "output": output.display().to_string(),
                }),
            )
            .unwrap();
            let read = run(
                "image-metadata",
                json!({ "input": output.display().to_string() }),
            )
            .unwrap();
            assert_eq!(read.data["dpi"], 300.0, "{format} {keep}");
        }
    }
}

#[test]
fn bitmaps_are_solid_when_a_background_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clear.png");
    RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]))
        .save(&source)
        .unwrap();
    for (background, expected) in [(Some("#ff0000"), [255, 0, 0, 255]), (None, [0, 0, 0, 0])] {
        let output = dir.path().join(format!("{}.bmp", background.is_some()));
        let mut args = json!({ "input": [source.display().to_string()], "format": "bmp", "output": output.display().to_string() });
        if let Some(background) = background {
            args["background"] = json!(background);
        }
        run("image-convert", args).unwrap();
        assert_eq!(
            super::common::load_rgba(&output).unwrap().get_pixel(3, 3).0,
            expected
        );
    }
}

#[test]
fn a_photo_that_was_cut_off_is_refused_when_removing_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let source = super::tests::exif_jpeg(dir.path(), 1);
    let bytes = std::fs::read(source).unwrap();
    let cut = dir.path().join("cut.jpg");
    std::fs::write(&cut, &bytes[..bytes.len() * 9 / 10]).unwrap();
    for location_only in [true, false] {
        let error = run(
            "remove-metadata",
            json!({ "input": [cut.display().to_string()], "location_only": location_only }),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("cut.jpg is incomplete"),
            "{error}"
        );
    }
}

#[test]
fn photo_edits_keep_metadata_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let source = super::tests::exif_jpeg(dir.path(), 6);
    let plan = r##"{"version":1,"turns":1,"adjust":{"exposure":0.2},"frame":{"style":"solid","width":0.1,"color":"#ffffff"}}"##;
    for extension in ["jpg", "png", "webp", "tiff"] {
        for keep in [true, false] {
            let output = dir.path().join(format!("edited-{keep}.{extension}"));
            run(
                "image-edit",
                json!({
                    "input": source.display().to_string(), "plan": plan,
                    "keep_metadata": keep, "output": output.display().to_string(),
                }),
            )
            .unwrap();
            let bytes = std::fs::read(&output).unwrap();
            let make = super::meta::read_exif(&bytes)
                .and_then(|exif| exif.get_field(exif::Tag::Make, exif::In::PRIMARY).cloned());
            assert_eq!(make.is_some(), keep, "{extension}");
            if keep {
                assert_eq!(
                    tag(&bytes, exif::Tag::Orientation).unwrap_or(1),
                    1,
                    "{extension}"
                );
            }
        }
    }
}

#[test]
fn still_takes_one_frame_and_every_size_fills_an_icns() {
    let dir = tempfile::tempdir().unwrap();
    let gif = dir.path().join("two.gif");
    let frames: Vec<String> = [[200, 0, 0, 255], [0, 0, 200, 255]]
        .into_iter()
        .enumerate()
        .map(|(index, color)| {
            let path = dir.path().join(format!("{index}.png"));
            RgbaImage::from_pixel(40, 30, Rgba(color))
                .save(&path)
                .unwrap();
            path.display().to_string()
        })
        .collect();
    run(
        "gif-maker",
        json!({ "input": frames, "width": 8, "output": gif.display().to_string() }),
    )
    .unwrap();
    assert_eq!(image::image_dimensions(&gif).unwrap(), (8, 6));
    let output = dir.path().join("still.png");
    run(
        "image-convert",
        json!({ "input": [gif.display().to_string()], "format": "png", "still": true, "output": output.display().to_string() }),
    )
    .unwrap();
    assert_eq!(
        super::animation::frame_count(&output, Format::Png).unwrap(),
        1
    );
    let icon = dir.path().join("icon.icns");
    run(
        "image-convert",
        json!({ "input": [output.display().to_string()], "format": "icns", "every_size": true, "output": icon.display().to_string() }),
    )
    .unwrap();
    let family = icns::IconFamily::read(std::fs::File::open(&icon).unwrap()).unwrap();
    let largest = family
        .available_icons()
        .iter()
        .map(|kind| kind.pixel_width())
        .max();
    assert_eq!((family.available_icons().len(), largest), (10, Some(1024)));
}

#[test]
fn metadata_can_tell_an_alpha_channel_from_real_transparency() {
    let dir = tempfile::tempdir().unwrap();
    for (alpha, transparent) in [(255, false), (100, true)] {
        let path = dir.path().join(format!("{alpha}.png"));
        RgbaImage::from_pixel(5, 5, Rgba([9, 9, 9, alpha]))
            .save(&path)
            .unwrap();
        let output = run(
            "image-metadata",
            json!({ "input": path.display().to_string(), "check_transparency": true }),
        )
        .unwrap();
        assert_eq!(output.data["has_alpha"], true);
        assert_eq!(output.data["transparent"], transparent);
    }
}
