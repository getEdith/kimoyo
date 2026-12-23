use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::png::PngEncoder;
use image::{
    DynamicImage, ExtendedColorType, GenericImageView, ImageEncoder, ImageFormat, Rgb32FImage,
    RgbImage, RgbaImage,
};
use serde_json::{Map, Value, json};

use super::common::{Format, detect, is_heif, load_rgba, sniff};
use crate::output::Output;
use crate::registry;
use crate::spec::validate;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn fixture(dir: &Path, source: &str, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(source),
        &path,
    )
    .unwrap();
    path
}

fn near(image: &RgbaImage, x: u32, y: u32, want: [u8; 3]) {
    let got = image.get_pixel(x, y).0;
    for channel in 0..3 {
        assert!(
            (i32::from(got[channel]) - i32::from(want[channel])).abs() <= 40,
            "pixel {x},{y} is {got:?}, wanted about {want:?}"
        );
    }
}

fn quadrants() -> RgbImage {
    RgbImage::from_fn(64, 48, |x, y| match (x < 32, y < 24) {
        (true, true) => image::Rgb([255, 0, 0]),
        (false, true) => image::Rgb([0, 255, 0]),
        (true, false) => image::Rgb([0, 0, 255]),
        (false, false) => image::Rgb([255, 255, 255]),
    })
}

fn check_quadrants(image: &RgbaImage) {
    assert_eq!(image.dimensions(), (64, 48));
    near(image, 8, 8, [255, 0, 0]);
    near(image, 56, 8, [0, 255, 0]);
    near(image, 8, 40, [0, 0, 255]);
    near(image, 56, 40, [255, 255, 255]);
}

fn png_bytes(raw: &[u8], width: u32, height: u32, color: ExtendedColorType) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(raw, width, height, color)
        .unwrap();
    bytes
}

fn translucent() -> RgbaImage {
    RgbaImage::from_fn(64, 48, |x, y| {
        let alpha = if x < 32 { 255 } else { 0 };
        let red = if y < 24 { 255 } else { 0 };
        image::Rgba([red, 0, 255 - red, alpha])
    })
}

#[test]
fn heic_and_avif_round_trip_with_transparency() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("alpha.png");
    translucent().save(&source).unwrap();
    for (alias, ext, format) in [
        ("png-to-heic", "heic", Format::Heic),
        ("png-to-avif", "avif", Format::Avif),
    ] {
        let target = dir.path().join(format!("alpha.{ext}"));
        let output = run(
            alias,
            json!({ "input": [source.display().to_string()], "output": target.display().to_string() }),
        )
        .unwrap();
        assert_eq!(output.data["format"], format.name());
        assert_eq!(detect(&target).unwrap(), format);
        let image = load_rgba(&target).unwrap();
        assert_eq!(image.dimensions(), (64, 48));
        assert!(
            image.get_pixel(8, 8).0[3] > 240,
            "{ext} lost the opaque half"
        );
        assert!(
            image.get_pixel(56, 8).0[3] < 16,
            "{ext} lost the transparent half"
        );
        near(&image, 8, 8, [255, 0, 0]);
        near(&image, 8, 40, [0, 0, 255]);
    }
}

#[test]
fn heic_metadata_is_removed_without_reencoding() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("quad.png");
    quadrants().save(&source).unwrap();
    let plain = dir.path().join("plain.heic");
    run(
        "image-convert",
        json!({ "input": [source.display().to_string()], "format": "heic", "output": plain.display().to_string() }),
    )
    .unwrap();
    let exif = b"MM\0*\0\0\0\x08\0\x01\x01\x0f\0\x02\0\0\0\x06\0\0\0\x1a\0\0\0\0Apple\0";
    let mut patch = heifer::MetadataPatch::default();
    patch.exif = heifer::MetadataAction::Replace(exif);
    let tagged = dir.path().join("tagged.heic");
    fs::write(
        &tagged,
        heifer::remux_metadata(&fs::read(&plain).unwrap(), &patch).unwrap(),
    )
    .unwrap();
    let before = run(
        "image-metadata",
        json!({ "input": tagged.display().to_string() }),
    )
    .unwrap();
    assert!(before.text.contains("Make: Apple"), "{}", before.text);
    let clean = dir.path().join("clean.heic");
    let output = run(
        "remove-metadata",
        json!({ "input": [tagged.display().to_string()], "output": clean.display().to_string() }),
    )
    .unwrap();
    assert_eq!(output.data["removed"], json!(["EXIF"]));
    assert_eq!(output.data["lossless"], true);
    assert!(
        heifer::read_metadata(&fs::read(&clean).unwrap())
            .unwrap()
            .exif
            .is_none()
    );
    check_quadrants(&load_rgba(&clean).unwrap());
}

#[test]
fn heic_grid_with_rotation_decodes_upright() {
    let dir = tempfile::tempdir().unwrap();
    let heic = fixture(dir.path(), "grid-rotated.heic", "photo.heic");
    assert_eq!(detect(&heic).unwrap(), Format::Heic);
    let image = load_rgba(&heic).unwrap();
    assert_eq!(image.dimensions(), (700, 1100));
    near(&image, 100, 100, [0, 0, 255]);
    near(&image, 600, 100, [255, 0, 0]);
    near(&image, 100, 1000, [255, 255, 255]);
    near(&image, 600, 1000, [0, 255, 0]);
    let renamed = fixture(dir.path(), "grid-rotated.heic", "no-extension");
    assert_eq!(detect(&renamed).unwrap(), Format::Heic);
    let jpg = dir.path().join("photo.jpg");
    let output = run(
        "heic-to-jpg",
        json!({ "input": [heic.display().to_string()], "output": jpg.display().to_string() }),
    )
    .unwrap();
    assert_eq!(output.data["format"], "jpeg");
    assert_eq!(image::open(&jpg).unwrap().dimensions(), (700, 1100));
    let meta = run(
        "image-metadata",
        json!({ "input": heic.display().to_string() }),
    )
    .unwrap();
    assert!(meta.text.starts_with("HEIC 700x1100"), "{}", meta.text);
    let resized = dir.path().join("small.png");
    run(
        "image-resize",
        json!({ "input": [heic.display().to_string()], "width": 70, "output": resized.display().to_string() }),
    )
    .unwrap();
    assert_eq!(image::open(&resized).unwrap().dimensions(), (70, 110));
}

#[test]
fn heif_brands_are_recognized() {
    assert!(is_heif(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"));
    assert!(is_heif(b"\0\0\0\x18ftypmif1\0\0\0\0mif1heix"));
    assert!(!is_heif(b"\0\0\0\x18ftypisom\0\0\0\0isomavc1"));
    assert_eq!(
        sniff(b"\0\0\0\x20ftypavif\0\0\0\0avifmif1miafMA1B"),
        Some(Format::Avif)
    );
    assert_eq!(
        sniff(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"),
        Some(Format::Heic)
    );
    assert_eq!(sniff(b"8BPS\0\x01"), Some(Format::Psd));
    assert_eq!(sniff(b"icns\0\0\0\x08"), Some(Format::Icns));
    assert_eq!(sniff(b"\0\0\0\x0cjP  \r\n\x87\n"), Some(Format::Jpeg2000));
}

#[test]
fn jpeg2000_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let jp2 = fixture(dir.path(), "quad.jp2", "quad.jp2");
    assert_eq!(detect(&jp2).unwrap(), Format::Jpeg2000);
    check_quadrants(&load_rgba(&jp2).unwrap());
}

fn psd(image: &RgbImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let mut bytes = b"8BPS".to_vec();
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 6]);
    bytes.extend_from_slice(&3u16.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&8u16.to_be_bytes());
    bytes.extend_from_slice(&3u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&0u16.to_be_bytes());
    for channel in 0..3 {
        bytes.extend(image.pixels().map(|pixel| pixel.0[channel]));
    }
    bytes
}

#[test]
fn psd_composite_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.psd");
    fs::write(&path, psd(&quadrants())).unwrap();
    assert_eq!(detect(&path).unwrap(), Format::Psd);
    check_quadrants(&load_rgba(&path).unwrap());
    let png = dir.path().join("flat.png");
    run(
        "psd-to-png",
        json!({ "input": [path.display().to_string()], "output": png.display().to_string() }),
    )
    .unwrap();
    check_quadrants(&image::open(&png).unwrap().to_rgba8());
}

#[test]
fn psd_rle_with_alpha_decodes() {
    let (width, height) = (6u32, 2u32);
    let mut bytes = b"8BPS".to_vec();
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 6]);
    bytes.extend_from_slice(&4u16.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&8u16.to_be_bytes());
    bytes.extend_from_slice(&3u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&1u16.to_be_bytes());
    let rows: [[u8; 6]; 4] = [
        [10, 10, 10, 200, 200, 200],
        [20, 20, 20, 20, 20, 20],
        [30, 30, 30, 30, 30, 30],
        [255, 255, 255, 0, 0, 0],
    ];
    let packed: Vec<Vec<u8>> = rows
        .iter()
        .map(|row| vec![0xfe, row[0], 0xfe, row[3]])
        .collect();
    for row in &packed {
        for _ in 0..height {
            bytes.extend_from_slice(&(row.len() as u16).to_be_bytes());
        }
    }
    for row in &packed {
        for _ in 0..height {
            bytes.extend_from_slice(row);
        }
    }
    let image = super::psd::decode(&bytes).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (6, 2));
    assert_eq!(image.get_pixel(1, 1).0, [10, 20, 30, 255]);
    assert_eq!(image.get_pixel(4, 0).0[3], 0);
}

fn translucent_psd(pixels: &[[u8; 4]], writer: Option<&str>, layer: &[u8]) -> Vec<u8> {
    let mut bytes = b"8BPS\0\x01\0\0\0\0\0\0\0\x04".to_vec();
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&(pixels.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&[0, 8, 0, 3, 0, 0, 0, 0]);
    let resources = writer.map_or_else(Vec::new, |name| {
        let mut version = vec![0, 0, 0, 1, 1];
        version.extend_from_slice(&(name.len() as u32).to_be_bytes());
        version.extend(name.encode_utf16().flat_map(u16::to_be_bytes));
        let mut block = b"8BIM\x03\xed\x02ab\0\0\0\0\x01z\0".to_vec();
        block.extend_from_slice(b"8BIM\x04\x21\0\0");
        block.extend_from_slice(&(version.len() as u32).to_be_bytes());
        block.extend(version);
        block
    });
    for section in [resources.as_slice(), layer] {
        bytes.extend_from_slice(&(section.len() as u32).to_be_bytes());
        bytes.extend_from_slice(section);
    }
    bytes.extend_from_slice(&[0, 0]);
    for channel in 0..4 {
        bytes.extend(pixels.iter().map(|pixel| pixel[channel]));
    }
    bytes
}

fn on_white(pixels: [[u8; 4]; 3]) -> [[u8; 4]; 3] {
    pixels.map(|[red, green, blue, alpha]| {
        let blend = |value: u8| {
            let (value, alpha) = (u32::from(value), u32::from(alpha));
            ((value * alpha + 255 * (255 - alpha) + 127) / 255) as u8
        };
        [blend(red), blend(green), blend(blue), alpha]
    })
}

fn check_psd(bytes: &[u8], expected: [[u8; 4]; 3]) {
    let image = super::psd::decode(bytes).unwrap().to_rgba8();
    for (pixel, wanted) in image.pixels().zip(expected) {
        for (value, wanted) in pixel.0.into_iter().zip(wanted) {
            assert!(value.abs_diff(wanted) <= 2, "{pixel:?} is not {wanted:?}");
        }
    }
}

#[test]
fn translucent_psd_colors_survive_with_and_without_a_white_matte() {
    let dark = [[100, 80, 160, 80], [200, 40, 20, 255], [100, 80, 160, 200]];
    check_psd(&translucent_psd(&dark, None, &[]), dark);
    check_psd(&translucent_psd(&on_white(dark), None, &[]), dark);
}

#[test]
fn light_psd_colors_follow_what_the_file_says_about_its_matte() {
    let light = [
        [230, 240, 235, 200],
        [220, 230, 240, 255],
        [225, 235, 245, 180],
    ];
    let photoshop = Some("Adobe Photoshop");
    check_psd(&translucent_psd(&on_white(light), photoshop, &[]), light);
    check_psd(
        &translucent_psd(&light, None, &light.map(|pixel| pixel[0])),
        light,
    );
}

#[test]
fn openexr_is_converted_from_linear_light() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("light.exr");
    let linear = Rgb32FImage::from_fn(8, 4, |x, _| {
        if x < 4 {
            image::Rgb([0.214, 0.214, 0.214])
        } else {
            image::Rgb([4.0, 0.0, 1.0])
        }
    });
    DynamicImage::ImageRgb32F(linear)
        .save_with_format(&path, ImageFormat::OpenExr)
        .unwrap();
    assert_eq!(detect(&path).unwrap(), Format::Exr);
    let image = load_rgba(&path).unwrap();
    assert_eq!(image.dimensions(), (8, 4));
    let gray = image.get_pixel(1, 1).0;
    assert!((125..=131).contains(&gray[0]), "{gray:?}");
    assert_eq!(image.get_pixel(6, 2).0, [255, 0, 255, 255]);
}

#[test]
fn writes_icns_with_every_size_up_to_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("wide.png");
    translucent().save(&source).unwrap();
    let target = dir.path().join("wide.icns");
    let output = run(
        "image-to-icns",
        json!({ "input": [source.display().to_string()], "output": target.display().to_string() }),
    )
    .unwrap();
    assert_eq!(output.data["format"], "icns");
    let family = icns::IconFamily::read(fs::File::open(&target).unwrap()).unwrap();
    let mut sizes: Vec<u32> = family
        .available_icons()
        .iter()
        .map(|kind| kind.pixel_width())
        .collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [16, 32, 32, 64]);
    let largest = load_rgba(&target).unwrap();
    assert_eq!(largest.dimensions(), (64, 64));
    assert!(largest.get_pixel(32, 4).0[3] < 16, "padding is transparent");
    near(&largest, 4, 20, [255, 0, 0]);
}

#[test]
fn jpeg_xl_is_read_by_content() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "quad.jxl", "no-extension");
    assert_eq!(detect(&plain).unwrap(), Format::Jxl);
    check_quadrants(&load_rgba(&plain).unwrap());
    let alpha = fixture(dir.path(), "quad-alpha.jxl", "alpha.jxl");
    let image = load_rgba(&alpha).unwrap();
    assert_eq!(image.get_pixel(8, 8).0[3], 255);
    assert_eq!(image.get_pixel(56, 8).0[3], 0);
    let png = dir.path().join("quad.png");
    let output = run(
        "jxl-to-png",
        json!({ "input": [alpha.display().to_string()], "output": png.display().to_string() }),
    )
    .unwrap();
    assert_eq!(output.data["format"], "png");
    let meta = run(
        "image-metadata",
        json!({ "input": alpha.display().to_string() }),
    )
    .unwrap();
    assert!(meta.text.starts_with("JXL 64x48"), "{}", meta.text);
    let refused = run(
        "image-resize",
        json!({ "input": [png.display().to_string()], "width": 32, "output": dir.path().join("x.jxl").display().to_string() }),
    )
    .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("JXL can be read but not written"),
        "{refused}"
    );
}

#[test]
fn icns_takes_the_largest_icon() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.icns");
    let small = RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 255]));
    let big = DynamicImage::ImageRgb8(image::imageops::resize(
        &quadrants(),
        128,
        128,
        image::imageops::FilterType::Nearest,
    ))
    .to_rgba8();
    let mut elements = Vec::new();
    for (kind, image) in [(b"icp4", &small), (b"ic07", &big)] {
        let png = png_bytes(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        );
        elements.extend_from_slice(kind);
        elements.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
        elements.extend_from_slice(&png);
    }
    let mut bytes = b"icns".to_vec();
    bytes.extend_from_slice(&(elements.len() as u32 + 8).to_be_bytes());
    bytes.extend_from_slice(&elements);
    fs::write(&path, bytes).unwrap();
    assert_eq!(detect(&path).unwrap(), Format::Icns);
    let image = load_rgba(&path).unwrap();
    assert_eq!(image.dimensions(), (128, 128));
    near(&image, 10, 10, [255, 0, 0]);
    near(&image, 120, 120, [255, 255, 255]);
}

fn ico(png: &[u8], side: u8) -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0, 1, 0, side, side, 0, 0, 1, 0, 32, 0];
    bytes.extend_from_slice(&(png.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(png);
    bytes
}

#[test]
fn ico_with_rgb_gray_and_palette_png_entries_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = quadrants();
    let gray = image::GrayImage::from_fn(64, 48, |x, _| image::Luma([(x * 4) as u8]));
    let cases = [
        png_bytes(rgb.as_raw(), 64, 48, ExtendedColorType::Rgb8),
        png_bytes(gray.as_raw(), 64, 48, ExtendedColorType::L8),
    ];
    for (index, png) in cases.iter().enumerate() {
        let path = dir.path().join(format!("icon-{index}.ico"));
        fs::write(&path, ico(png, 64)).unwrap();
        let image = load_rgba(&path).unwrap();
        assert_eq!(image.dimensions(), (64, 48));
        if index == 0 {
            check_quadrants(&image);
        } else {
            assert_eq!(image.get_pixel(10, 5).0, [40, 40, 40, 255]);
        }
    }
    let mut palette = Vec::new();
    {
        let mut encoder = png::Encoder::new(Cursor::new(&mut palette), 4, 2);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![255, 0, 0, 0, 0, 255]);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, 0, 1, 1, 1, 1, 0, 0]).unwrap();
    }
    let path = dir.path().join("palette.ico");
    fs::write(&path, ico(&palette, 4)).unwrap();
    let image = load_rgba(&path).unwrap();
    assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(image.get_pixel(3, 0).0, [0, 0, 255, 255]);
}

#[test]
fn unreadable_new_formats_fail_as_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        (
            "broken.heic",
            b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec(),
        ),
        ("broken.psd", b"8BPS\0\x01\0\0".to_vec()),
        ("broken.icns", b"icns\0\0\0\x10ic07\0\0".to_vec()),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        let error = load_rgba(&path).unwrap_err();
        assert!(
            error.downcast_ref::<crate::spec::Unsupported>().is_some(),
            "{name}: {error:#}"
        );
    }
}

fn every_color_type() -> Vec<DynamicImage> {
    let picture = image::Rgba32FImage::from_fn(37, 23, |x, y| {
        image::Rgba([
            x as f32 / 36.0,
            y as f32 / 22.0,
            (x + y) as f32 / 58.0,
            1.0 - x as f32 / 72.0,
        ])
    });
    let picture = DynamicImage::ImageRgba32F(picture);
    vec![
        DynamicImage::ImageLuma8(picture.to_luma8()),
        DynamicImage::ImageLumaA8(picture.to_luma_alpha8()),
        DynamicImage::ImageRgb8(picture.to_rgb8()),
        DynamicImage::ImageRgba8(picture.to_rgba8()),
        DynamicImage::ImageLuma16(picture.to_luma16()),
        DynamicImage::ImageLumaA16(picture.to_luma_alpha16()),
        DynamicImage::ImageRgb16(picture.to_rgb16()),
        DynamicImage::ImageRgba16(picture.to_rgba16()),
    ]
}

fn library_bytes(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

#[test]
fn pictures_are_written_exactly_as_the_library_writes_them() {
    use super::common::{Encoding, compact, encode, save_png, write_tiff};
    let dir = tempfile::tempdir().unwrap();
    for image in every_color_type() {
        let color = image.color();
        for (format, library, gray, deep) in [
            (Format::Bmp, ImageFormat::Bmp, false, false),
            (Format::Tiff, ImageFormat::Tiff, false, true),
            (Format::Qoi, ImageFormat::Qoi, false, false),
            (Format::Tga, ImageFormat::Tga, true, false),
        ] {
            assert_eq!(
                encode(&image, format, Encoding::default()).unwrap(),
                library_bytes(&compact(&image, gray, deep), library),
                "{format:?} {color:?}"
            );
        }
        let mut tiff = Cursor::new(Vec::new());
        let written = image.write_to(&mut tiff, ImageFormat::Tiff);
        assert_eq!(
            write_tiff(&image, None).ok(),
            written.is_ok().then(|| tiff.into_inner()),
            "{color:?}"
        );
        assert_eq!(
            encode(&image, Format::Farbfeld, Encoding::default()).unwrap(),
            library_bytes(
                &DynamicImage::ImageRgba16(image.to_rgba16()),
                ImageFormat::Farbfeld
            ),
            "{color:?}"
        );
        let mut png = Vec::new();
        image.write_with_encoder(PngEncoder::new(&mut png)).unwrap();
        assert_eq!(png, library_bytes(&image, ImageFormat::Png), "{color:?}");
        let (ours, theirs) = (dir.path().join("ours.png"), dir.path().join("theirs.png"));
        save_png(&image.to_rgb8(), &ours).unwrap();
        image.to_rgb8().save(&theirs).unwrap();
        assert_eq!(fs::read(ours).unwrap(), fs::read(theirs).unwrap());
        let page = DynamicImage::ImageRgb8(image.to_rgb8());
        for (name, library) in [("png", ImageFormat::Png), ("webp", ImageFormat::WebP)] {
            assert_eq!(
                crate::tools::pdf::render::encode(&image.to_rgba8(), name, 90).unwrap(),
                library_bytes(&page, library),
                "page {name} {color:?}"
            );
        }
    }
}
