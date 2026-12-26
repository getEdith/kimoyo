use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView as _, Rgb, RgbImage, Rgba, RgbaImage};
use img_parts::ImageEXIF as _;
use serde_json::{Value, json};

use super::example_tests::fixtures;
use super::image::edge_tests::{run_invalid, run_ok, text};
use crate::output::Output;

const TOOL: &str = "file-thumbnail";

fn sample(name: &str) -> String {
    text(&fixtures().path(name))
}

fn thumbnail(output: &Output) -> DynamicImage {
    image::open(&output.files[0]).unwrap()
}

fn entry(output: &Output, index: usize) -> &Value {
    &output.data["results"][index]
}

fn picture(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let path = dir.join(name);
    RgbImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            Rgb([220, 30, 30])
        } else {
            Rgb([30, 30, 220])
        }
    })
    .save(&path)
    .unwrap();
    path
}

fn near(pixel: Rgba<u8>, wanted: [u8; 3]) -> bool {
    pixel
        .0
        .iter()
        .zip(wanted)
        .all(|(&got, want)| got.abs_diff(want) < 24)
}

fn assert_made(result: &Value, kind: &str, width: u32, height: u32) {
    assert_eq!(result["kind"], json!(kind), "{result}");
    assert_eq!(result["width"], json!(width), "{result}");
    assert_eq!(result["height"], json!(height), "{result}");
    assert!(result.get("error").is_none(), "{result}");
    let written = image::open(result["output"].as_str().unwrap()).unwrap();
    assert_eq!(written.dimensions(), (width, height), "{result}");
}

#[test]
fn every_kind_of_file_fits_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let names = [
        "photo", "gif", "avif", "svg", "pdf", "h264", "hevc", "wav", "docx", "pptx",
    ];
    let inputs: Vec<String> = names.iter().map(|name| sample(name)).collect();
    let output = run_ok(
        TOOL,
        json!({ "input": inputs, "max_width": 200, "max_height": 100, "output": text(dir.path()) }),
    );
    assert_eq!(output.data["failed"], json!(0), "{}", output.text);
    assert_eq!(output.files.len(), names.len());
    let results = output.data["results"].as_array().unwrap();
    for ((result, input), name) in results.iter().zip(&inputs).zip(names) {
        assert_eq!(result["source"], json!(input));
        let (width, height) = (
            result["width"].as_u64().unwrap() as u32,
            result["height"].as_u64().unwrap() as u32,
        );
        assert!(width <= 200 && height <= 100, "{result}");
        let kind = match name {
            "svg" | "pdf" => name,
            "h264" | "hevc" => "video",
            "wav" => "audio",
            "docx" | "pptx" => "document",
            _ => "image",
        };
        assert_made(result, kind, width, height);
    }
    assert_made(&results[0], "image", 133, 100);
    assert_made(&results[1], "image", 64, 64);
    assert_made(&results[3], "svg", 100, 100);
    assert_made(&results[7], "audio", 200, 100);
    assert_made(&results[9], "document", 178, 100);
}

#[test]
fn wide_and_tall_pictures_keep_their_aspect() {
    let dir = tempfile::tempdir().unwrap();
    let wide = picture(dir.path(), "wide.png", 1_000, 250);
    let tall = picture(dir.path(), "tall.png", 250, 1_000);
    let sliver = picture(dir.path(), "sliver.png", 2_000, 2);
    let output = run_ok(
        TOOL,
        json!({
            "input": [text(&wide), text(&tall), text(&sliver)],
            "max_width": 300,
            "max_height": 120,
            "output": text(&dir.path().join("out")),
        }),
    );
    assert_made(entry(&output, 0), "image", 300, 75);
    assert_made(entry(&output, 1), "image", 30, 120);
    assert_made(entry(&output, 2), "image", 300, 1);
}

#[test]
fn small_sources_grow_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let small = picture(dir.path(), "small.png", 40, 20);
    let inputs = json!([text(&small), sample("svg"), sample("pptx"), sample("h264")]);
    let still = run_ok(
        TOOL,
        json!({ "input": inputs, "max_width": 1_440, "max_height": 1_440, "output": text(&dir.path().join("a")) }),
    );
    let clip = entry(&still, 3);
    let (width, height) = (
        clip["width"].as_u64().unwrap() as u32,
        clip["height"].as_u64().unwrap() as u32,
    );
    assert!(width < 1_440 && height < 1_440);
    assert_made(entry(&still, 0), "image", 40, 20);
    assert_made(entry(&still, 1), "svg", 120, 120);
    assert_made(entry(&still, 2), "document", 720, 405);
    let grown = run_ok(
        TOOL,
        json!({ "input": inputs, "max_width": 1_440, "max_height": 1_440, "upscale": true, "output": text(&dir.path().join("b")) }),
    );
    assert_made(entry(&grown, 0), "image", 1_440, 720);
    assert_made(entry(&grown, 1), "svg", 1_440, 1_440);
    assert_made(entry(&grown, 2), "document", 1_440, 810);
    assert_eq!(
        entry(&grown, 3)["width"]
            .as_u64()
            .max(entry(&grown, 3)["height"].as_u64()),
        Some(1_440)
    );
}

#[test]
fn a_bad_file_does_not_stop_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let good = picture(dir.path(), "good.png", 80, 60);
    let notes = dir.path().join("notes.txt");
    fs::write(&notes, "just words").unwrap();
    let torn = dir.path().join("torn.png");
    let bytes = fs::read(&good).unwrap();
    fs::write(&torn, &bytes[..bytes.len() / 2]).unwrap();
    let clip = dir.path().join("clip.mp4");
    fs::write(&clip, "not a movie").unwrap();
    let page = dir.path().join("page.pdf");
    fs::write(&page, "not a page").unwrap();
    let letter = dir.path().join("letter.docx");
    fs::write(&letter, "not a letter").unwrap();
    let voice = dir.path().join("voice.wav");
    fs::write(&voice, "not a voice").unwrap();
    let inputs = [&notes, &torn, &clip, &page, &letter, &voice, &good];
    let output = run_ok(
        TOOL,
        json!({ "input": inputs.map(|path| text(path)), "output": text(&dir.path().join("out")) }),
    );
    let kinds = [
        Value::Null,
        json!("image"),
        json!("video"),
        json!("pdf"),
        json!("document"),
        json!("audio"),
    ];
    for (index, kind) in kinds.iter().enumerate() {
        let failed = entry(&output, index);
        assert_eq!(&failed["kind"], kind, "{failed}");
        assert_eq!(failed["output"], Value::Null, "{failed}");
        assert_eq!(failed["width"], Value::Null, "{failed}");
        let name = inputs[index].file_name().unwrap().to_str().unwrap();
        assert!(failed["error"].as_str().unwrap().contains(name), "{failed}");
    }
    assert_made(entry(&output, 6), "image", 80, 60);
    assert_eq!(output.data["failed"], json!(6));
    assert_eq!(output.files.len(), 1);
    assert_eq!(fs::read_dir(dir.path().join("out")).unwrap().count(), 1);
}

#[test]
fn a_page_of_a_pdf_can_be_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(dir.path(), "first.png", 200, 100);
    let green = dir.path().join("second.png");
    RgbImage::from_pixel(100, 200, Rgb([20, 200, 40]))
        .save(&green)
        .unwrap();
    let pdf = dir.path().join("two.pdf");
    run_ok(
        "images-to-pdf",
        json!({ "input": [text(&red), text(&green)], "page_size": "fit", "margin": 0, "output": text(&pdf) }),
    );
    let page = |number: u32| {
        run_ok(
            TOOL,
            json!({ "input": [text(&pdf)], "page": number, "max_width": 50, "max_height": 50, "output": text(&dir.path().join(format!("page-{number}.png"))) }),
        )
    };
    let first = page(1);
    assert_made(entry(&first, 0), "pdf", 50, 25);
    let second = page(2);
    assert_made(entry(&second, 0), "pdf", 25, 50);
    assert!(near(thumbnail(&second).get_pixel(12, 25), [20, 200, 40]));
    let missing = page(3);
    assert_eq!(missing.data["failed"], json!(1));
    assert_eq!(
        entry(&missing, 0)["error"],
        json!("page 3 is out of range; the document has 2 pages")
    );
}

#[test]
fn an_encrypted_pdf_takes_its_password() {
    let dir = tempfile::tempdir().unwrap();
    let input = json!([sample("locked_pdf")]);
    let locked = run_ok(
        TOOL,
        json!({ "input": input, "output": text(&dir.path().join("a.png")) }),
    );
    assert!(
        entry(&locked, 0)["error"]
            .as_str()
            .unwrap()
            .contains("password")
    );
    let opened = run_ok(
        TOOL,
        json!({ "input": input, "password": "correct-horse", "output": text(&dir.path().join("b.png")) }),
    );
    assert_eq!(opened.data["failed"], json!(0));
}

#[test]
fn photos_are_turned_upright() {
    let dir = tempfile::tempdir().unwrap();
    let plain = picture(dir.path(), "plain.jpg", 80, 40);
    let mut jpeg = img_parts::jpeg::Jpeg::from_bytes(fs::read(&plain).unwrap().into()).unwrap();
    let mut exif = b"II\x2a\x00\x08\x00\x00\x00\x01\x00".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 0x03, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    jpeg.set_exif(Some(exif.into()));
    let turned = dir.path().join("turned.jpg");
    fs::write(&turned, jpeg.encoder().bytes()).unwrap();
    let output = run_ok(
        TOOL,
        json!({ "input": [text(&turned)], "max_width": 40, "max_height": 40, "output": text(&dir.path().join("up.png")) }),
    );
    assert_made(entry(&output, 0), "image", 20, 40);
    let upright = thumbnail(&output);
    assert!(near(upright.get_pixel(10, 5), [220, 30, 30]));
    assert!(near(upright.get_pixel(10, 35), [30, 30, 220]));
}

#[test]
fn the_poster_frame_follows_the_time() {
    let dir = tempfile::tempdir().unwrap();
    let input = sample("h264");
    let frame = |name: &str, time: Option<f64>| {
        let mut args = json!({ "input": [input], "output": text(&dir.path().join(name)) });
        if let Some(time) = time {
            args["time"] = json!(time);
        }
        thumbnail(&run_ok(TOOL, args)).to_rgb8()
    };
    let end = run_ok("video-inspector", json!({ "input": input })).data["duration"]
        .as_f64()
        .unwrap();
    let wanted = run_ok(
        "video-frames",
        json!({ "input": input, "at": [format!("{:.3}", end * 0.1)], "output": text(&dir.path().join("wanted.png")) }),
    );
    let default = frame("default.png", None);
    assert_eq!(default, thumbnail(&wanted).to_rgb8());
    let late = frame("late.png", Some(end * 0.9));
    assert_ne!(default, late);
    assert_eq!(frame("last.png", Some(end)), frame("past.png", Some(900.0)));
}

#[test]
fn audio_is_drawn_as_a_waveform() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_ok(
        TOOL,
        json!({ "input": [sample("wav")], "max_width": 260, "max_height": 80, "output": text(&dir.path().join("wave.png")) }),
    );
    let drawn = run_ok(
        "audio-waveform",
        json!({ "input": sample("wav"), "width": 260, "height": 80, "output": text(&dir.path().join("tool.png")) }),
    );
    assert_eq!(thumbnail(&output).to_rgb8(), thumbnail(&drawn).to_rgb8());
}

#[test]
fn transparent_edges_keep_their_color() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dot.png");
    RgbaImage::from_fn(400, 400, |x, y| {
        let (dx, dy) = (x as i32 - 200, y as i32 - 200);
        if dx * dx + dy * dy < 150 * 150 {
            Rgba([250, 250, 250, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    })
    .save(&input)
    .unwrap();
    let output = run_ok(
        TOOL,
        json!({ "input": [text(&input)], "max_width": 50, "max_height": 50, "output": text(&dir.path().join("out.png")) }),
    );
    let small = thumbnail(&output).to_rgba8();
    assert_eq!(small.get_pixel(0, 0).0[3], 0);
    assert!(
        small
            .pixels()
            .filter(|pixel| pixel.0[3] > 32)
            .all(|pixel| pixel.0[0] > 235)
    );
}

#[test]
fn formats_come_from_the_option_or_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "in.png", 64, 48);
    for (name, format) in [
        ("a.png", "png"),
        ("a.jpg", "jpeg"),
        ("a.webp", "webp"),
        ("a.qoi", "qoi"),
        ("a.ppm", "pnm"),
        ("a.ff", "farbfeld"),
    ] {
        let named = run_ok(
            TOOL,
            json!({ "input": [text(&input)], "output": text(&dir.path().join(name)) }),
        );
        assert_eq!(named.data["format"], json!(format));
        assert_made(entry(&named, 0), "image", 64, 48);
        let chosen = run_ok(
            TOOL,
            json!({ "input": [text(&input)], "format": format, "output": format!("{}/", text(&dir.path().join(format))) }),
        );
        assert_eq!(
            chosen.files[0].extension(),
            Path::new(name).extension(),
            "{format}"
        );
    }
    let refused = run_invalid(
        TOOL,
        json!({ "input": [text(&input)], "output": text(&dir.path().join("a.gif")) }),
    );
    assert!(refused.contains(".gif"), "{refused}");
    let replaced = run_invalid(
        TOOL,
        json!({ "input": [text(&input)], "output": text(&input), "overwrite": true }),
    );
    assert!(replaced.contains("input file"), "{replaced}");
}
