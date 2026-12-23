use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffEncoder;
use image::{DynamicImage, ImageBuffer, ImageEncoder, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use img_parts::ImageEXIF;
use img_parts::jpeg::Jpeg;
use lopdf::Document;
use moxcms::{ColorProfile, DataColorSpace, ToneReprCurve};
use serde_json::{Value, json};

use super::common::{Format, decode_bytes, decoder_for, load, sniff};
use super::profile::{FrameColors, from_tags, to_srgb};
use crate::cli::run_tool;
use crate::output::Output;
use crate::registry;

const PATCHES: [([u8; 3], [u8; 3]); 16] = [
    ([255, 0, 0], [255, 0, 0]),
    ([0, 255, 0], [0, 255, 0]),
    ([0, 0, 255], [0, 0, 255]),
    ([255, 255, 0], [255, 255, 0]),
    ([0, 255, 255], [0, 255, 255]),
    ([255, 0, 255], [255, 0, 255]),
    ([128, 128, 128], [128, 128, 128]),
    ([255, 255, 255], [255, 255, 255]),
    ([204, 102, 51], [219, 94, 32]),
    ([51, 153, 102], [0, 156, 97]),
    ([77, 77, 179], [77, 77, 185]),
    ([230, 179, 153], [240, 176, 149]),
    ([26, 26, 26], [26, 26, 26]),
    ([153, 51, 128], [166, 40, 131]),
    ([102, 179, 26], [70, 181, 0]),
    ([0, 0, 0], [0, 0, 0]),
];

fn p3() -> Vec<u8> {
    super::profile::encoded(&ColorProfile::new_display_p3()).unwrap()
}

fn sheet() -> RgbImage {
    RgbImage::from_fn(640, 400, |x, y| {
        Rgb(PATCHES[(y / 100 * 4 + x / 160) as usize].0)
    })
}

fn inked() -> RgbImage {
    RgbImage::from_fn(640, 400, |x, y| {
        if (200..440).contains(&x) && (150..250).contains(&y) {
            Rgb([153, 51, 128])
        } else {
            Rgb([255, 255, 255])
        }
    })
}

fn png(image: &DynamicImage, icc: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = PngEncoder::new(&mut bytes);
    if let Some(icc) = icc {
        encoder.set_icc_profile(icc).unwrap();
    }
    image.write_with_encoder(encoder).unwrap();
    bytes
}

fn jpeg(image: &DynamicImage, icc: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 95);
    if let Some(icc) = icc {
        encoder.set_icc_profile(icc).unwrap();
    }
    image.write_with_encoder(encoder).unwrap();
    bytes
}

fn tiff(image: &DynamicImage, icc: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut bytes);
    if let Some(icc) = icc {
        encoder.set_icc_profile(icc).unwrap();
    }
    image.write_with_encoder(encoder).unwrap();
    bytes.into_inner()
}

pub fn patches(kind: &str, tagged: bool) -> Vec<u8> {
    let icc = tagged.then(p3);
    match kind {
        "moving" => animated(icc),
        "inked" => png(&DynamicImage::ImageRgb8(inked()), icc),
        "jpg" => jpeg(&DynamicImage::ImageRgb8(sheet()), icc),
        _ => png(&DynamicImage::ImageRgb8(sheet()), icc),
    }
}

fn run(name: &str, args: Value) -> Output {
    run_tool(
        &registry::find(name).unwrap(),
        args.as_object().cloned().unwrap(),
    )
    .unwrap()
}

fn check(image: &DynamicImage, most: i32) {
    let image = image.to_rgb8();
    let (width, height) = image.dimensions();
    let mut total = 0;
    for (index, (_, want)) in PATCHES.iter().enumerate() {
        let (column, row) = (index as u32 % 4, index as u32 / 4);
        let got = image
            .get_pixel(
                column * width / 4 + width / 8,
                row * height / 4 + height / 8,
            )
            .0;
        for channel in 0..3 {
            let off = (i32::from(got[channel]) - i32::from(want[channel])).abs();
            assert!(
                off <= most,
                "patch {index} is {got:?}, Apple shows {want:?}"
            );
            total += off;
        }
    }
    assert!(total <= 48, "the patches are {total} levels off in sum");
}

fn load_as_stored(path: &Path) -> anyhow::Result<DynamicImage> {
    let bytes = fs::read(path)?;
    let format = sniff(&bytes).unwrap();
    Ok(DynamicImage::from_decoder(decoder_for(
        Cursor::new(bytes.as_slice()),
        format,
    )?)?)
}

#[test]
fn patches_match_apple() {
    let image = DynamicImage::ImageRgb8(sheet());
    check(
        &decode_bytes(&png(&image, Some(p3())), Format::Png).unwrap(),
        3,
    );
    check(
        &decode_bytes(&tiff(&image, Some(p3())), Format::Tiff).unwrap(),
        3,
    );
    check(
        &decode_bytes(&jpeg(&image, Some(p3())), Format::Jpeg).unwrap(),
        4,
    );
    let deep = DynamicImage::ImageRgb16(image.to_rgb16());
    let deep = decode_bytes(&png(&deep, Some(p3())), Format::Png).unwrap();
    assert!(matches!(deep, DynamicImage::ImageRgb16(_)));
    check(&deep, 3);
}

#[test]
fn kept_metadata_brings_no_profile_for_converted_colors() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("photo.jpg");
    let camera = super::tests::exif_jpeg(dir.path(), 1);
    let camera = Jpeg::from_bytes(fs::read(camera).unwrap().into()).unwrap();
    let mut photo = Jpeg::from_bytes(patches("jpg", true).into()).unwrap();
    photo.set_exif(camera.exif());
    fs::write(&source, photo.encoder().bytes()).unwrap();
    for format in ["png", "jpeg", "webp", "tiff"] {
        let kept = dir.path().join(format!("kept.{format}"));
        run(
            "image-convert",
            json!({ "input": [source], "format": format, "keep_metadata": true, "output": kept }),
        );
        let bytes = fs::read(&kept).unwrap();
        assert!(super::meta::read_exif(&bytes).is_some(), "{format}");
        let mut decoder = decoder_for(Cursor::new(&bytes), sniff(&bytes).unwrap()).unwrap();
        assert_eq!(decoder.icc_profile().unwrap(), None, "{format}");
        check(&load_as_stored(&kept).unwrap(), 6);
    }
}

#[test]
fn srgb_and_untagged_pictures_do_not_change() {
    let busy = RgbImage::from_fn(256, 256, |x, y| {
        Rgb([x as u8, y as u8, (x * 7 + y * 13) as u8])
    });
    let srgb = ColorProfile::new_srgb().encode().unwrap();
    for image in [
        DynamicImage::ImageRgb8(busy.clone()),
        DynamicImage::ImageRgb16(DynamicImage::ImageRgb8(busy).to_rgb16()),
    ] {
        for icc in [None, Some(srgb.clone())] {
            let read = decode_bytes(&png(&image, icc), Format::Png).unwrap();
            assert_eq!(read.as_bytes(), image.as_bytes());
        }
    }
}

const GRAY_AS_SHOWN_BY_MACOS: [(f32, [(u8, u8); 6]); 2] = [
    (
        2.2,
        [
            (17, 9),
            (34, 29),
            (51, 48),
            (68, 66),
            (170, 172),
            (255, 255),
        ],
    ),
    (
        1.8,
        [
            (17, 21),
            (34, 45),
            (51, 66),
            (68, 86),
            (170, 184),
            (255, 255),
        ],
    ),
];

#[test]
fn gray_profiles_match_apple() {
    let ramp = DynamicImage::ImageLuma8(ImageBuffer::from_fn(256, 4, |x, _| Luma([x as u8])));
    for (gamma, levels) in GRAY_AS_SHOWN_BY_MACOS {
        let icc = ColorProfile::new_gray_with_gamma(gamma).encode().unwrap();
        let read = decode_bytes(&png(&ramp, Some(icc.clone())), Format::Png).unwrap();
        let DynamicImage::ImageLuma8(read) = read else {
            panic!("a gray picture stopped being gray");
        };
        let colors = FrameColors::new(Some(icc)).unwrap();
        for (level, want) in levels {
            let got = read.get_pixel(u32::from(level), 0).0[0];
            assert!(
                got.abs_diff(want) <= 2,
                "gamma {gamma}: {level} is {got}, macOS {want}"
            );
            let mut frame = RgbaImage::from_pixel(1, 1, Rgba([level, level, level, 200]));
            colors.convert(&mut frame);
            assert_eq!(frame.get_pixel(0, 0).0, [got, got, got, 200]);
        }
    }
}

#[test]
fn the_macos_gray_profile_holds_the_srgb_curve_and_changes_nothing() {
    let ramp = DynamicImage::ImageLuma8(ImageBuffer::from_fn(256, 4, |x, _| Luma([x as u8])));
    let mut standard = ColorProfile::new_gray_with_gamma(2.2);
    standard.gray_trc = Some(ToneReprCurve::Lut(
        (0..1024)
            .map(|step| {
                let value = f64::from(step) / 1023.0;
                let linear = if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                };
                (linear * 65535.0).round() as u16
            })
            .collect(),
    ));
    for icc in [standard.encode().unwrap(), p3()] {
        let same = decode_bytes(&png(&ramp, Some(icc)), Format::Png).unwrap();
        assert_eq!(same.as_bytes(), ramp.as_bytes());
    }
}

#[test]
fn transparency_survives_the_conversion() {
    let mut image = DynamicImage::ImageRgba8(RgbaImage::from_fn(256, 1, |x, _| {
        Rgba([51, 153, 102, x as u8])
    }));
    to_srgb(&mut image, &p3());
    let image = image.to_rgba8();
    for x in 0..256 {
        let [red, green, blue, alpha] = image.get_pixel(x, 0).0;
        assert_eq!(u32::from(alpha), x);
        assert!(red <= 1 && green.abs_diff(156) <= 1 && blue.abs_diff(97) <= 1);
    }
}

#[test]
fn unusable_profiles_count_as_srgb() {
    let image = DynamicImage::ImageRgb8(sheet());
    let good = p3();
    let mut cmyk = good.clone();
    cmyk[16..20].copy_from_slice(b"CMYK");
    let mut noise = good.clone();
    for (index, byte) in noise.iter_mut().enumerate().skip(128) {
        *byte = (index * 31 % 251) as u8;
    }
    for icc in [
        vec![0; 4],
        b"not a profile".to_vec(),
        good[..good.len() / 2].to_vec(),
        noise,
        cmyk,
    ] {
        let read = decode_bytes(&png(&image, Some(icc)), Format::Png).unwrap();
        assert_eq!(read.as_bytes(), image.as_bytes());
    }
}

#[test]
fn hdr_pictures_stay_as_they_are_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let image = DynamicImage::ImageRgb8(sheet());
    for (name, profile) in [
        ("pq", ColorProfile::new_bt2020_pq()),
        ("hlg", ColorProfile::new_bt2020_hlg()),
    ] {
        let input = dir.path().join(format!("{name}.png"));
        fs::write(&input, png(&image, Some(profile.encode().unwrap()))).unwrap();
        assert_eq!(load(&input).unwrap().as_bytes(), image.as_bytes());
        let twice = [&input, &input];
        let output = run(
            "image-combine",
            json!({ "input": twice, "output": dir.path().join(format!("{name}-out.png")) }),
        );
        let notes = output.data["notes"].as_array().unwrap();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].as_str().unwrap().contains("HDR picture"));
    }
}

#[test]
fn avif_color_tags_become_profiles() {
    assert!(from_tags(1, 13).is_none());
    assert!(from_tags(2, 2).is_none());
    assert!(from_tags(2, 13).is_none());
    assert!(from_tags(300, 13).is_none());
    let mut image = DynamicImage::ImageRgb8(sheet());
    to_srgb(&mut image, &from_tags(12, 13).unwrap());
    check(&image, 3);
    let hdr = ColorProfile::new_from_slice(&from_tags(9, 16).unwrap()).unwrap();
    assert_eq!(hdr.color_space, DataColorSpace::Rgb);
    let mut same = DynamicImage::ImageRgb8(sheet());
    to_srgb(&mut same, &from_tags(9, 16).unwrap());
    assert_eq!(same.as_bytes(), sheet().as_raw());
}

fn animated(icc: Option<Vec<u8>>) -> Vec<u8> {
    let sheet = sheet();
    let mut bytes = Vec::new();
    let mut info = png::Info::with_size(640, 400);
    info.color_type = png::ColorType::Rgb;
    info.icc_profile = icc.map(Into::into);
    let mut encoder = png::Encoder::with_info(&mut bytes, info).unwrap();
    encoder.set_animated(2, 0).unwrap();
    encoder.set_frame_delay(1, 10).unwrap();
    let mut writer = encoder.write_header().unwrap();
    for _ in 0..2 {
        writer.write_image_data(sheet.as_raw()).unwrap();
    }
    writer.finish().unwrap();
    bytes
}

#[test]
fn every_frame_of_an_animation_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("moving.png");
    fs::write(&input, animated(Some(p3()))).unwrap();
    let frames = run(
        "gif-frames",
        json!({ "input": input, "output": dir.path().join("frames") }),
    );
    let pictures: Vec<_> = frames.files.iter().filter(|file| file.is_file()).collect();
    assert_eq!(pictures.len(), 2);
    for picture in pictures {
        check(&load_as_stored(picture).unwrap(), 3);
    }
    let small = dir.path().join("small.png");
    run(
        "image-resize",
        json!({ "input": [input], "width": 400, "output": small }),
    );
    check(&load_as_stored(&small).unwrap(), 3);
}

#[test]
fn cleaning_a_tiff_keeps_pixels_and_profile() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tiff");
    let image = DynamicImage::ImageRgb8(sheet());
    fs::write(&input, tiff(&image, Some(p3()))).unwrap();
    let kept = dir.path().join("kept.tiff");
    run(
        "remove-metadata",
        json!({ "input": [input], "output": kept }),
    );
    assert_eq!(load_as_stored(&kept).unwrap().as_bytes(), image.as_bytes());
    check(&load(&kept).unwrap(), 3);
    let bare = dir.path().join("bare.tiff");
    run(
        "remove-metadata",
        json!({ "input": [input], "strip_icc": true, "output": bare }),
    );
    check(&load_as_stored(&bare).unwrap(), 3);
}

#[test]
fn a_jpeg_in_a_pdf_keeps_its_bytes_and_profile() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.jpg");
    let bytes = patches("jpg", true);
    fs::write(&input, &bytes).unwrap();
    let pdf = dir.path().join("out.pdf");
    run("images-to-pdf", json!({ "input": [input], "output": pdf }));
    let doc = Document::load(&pdf).unwrap();
    let picture = doc
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .find(|stream| stream.content == bytes)
        .unwrap();
    let space = picture.dict.get(b"ColorSpace").unwrap().as_array().unwrap();
    assert_eq!(space[0].as_name().unwrap(), b"ICCBased");
    let shown = dir.path().join("shown");
    let output = run("pdf-to-image", json!({ "input": pdf, "output": shown }));
    let page = output.files.iter().find(|file| file.is_file()).unwrap();
    check(&load_as_stored(page).unwrap(), 5);
    let pulled = run(
        "pdf-images",
        json!({ "input": pdf, "format": "png", "output": dir.path().join("pulled") }),
    );
    let picture = pulled.files.iter().find(|file| file.is_file()).unwrap();
    check(&load_as_stored(picture).unwrap(), 4);
}
