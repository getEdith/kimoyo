use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::{Map, Value, json};

use super::vision::{Line, Rect, Redaction, Style, layout, reading_order, redact};
use crate::output::Output;
use crate::registry;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    let args = validate(found.tool.params, map)?;
    (found.tool.run)(&args)
}

fn save(dir: &Path, name: &str, image: &RgbaImage) -> PathBuf {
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

fn line(text: &str, x: f64, y: f64, width: f64, height: f64) -> Line {
    Line {
        text: text.to_owned(),
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        confidence: 1.0,
    }
}

fn gradient(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 255 / width.max(2)) as u8,
            (y * 255 / height.max(2)) as u8,
            128,
            255,
        ])
    })
}

#[test]
fn reading_order_joins_rows_and_marks_gaps() {
    let lines = vec![
        line("Footer", 0.1, 0.8, 0.3, 0.05),
        line("right", 0.6, 0.11, 0.2, 0.05),
        line("Title", 0.1, 0.1, 0.3, 0.05),
        line("second", 0.1, 0.17, 0.3, 0.05),
    ];
    let ordered = reading_order(lines);
    let texts: Vec<&str> = ordered.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["Title", "right", "second", "Footer"]);
    assert_eq!(layout(&ordered), "Title  right\nsecond\n\nFooter");
    assert_eq!(layout(&[]), "");
}

#[test]
fn reading_order_survives_inconsistent_comparisons() {
    let lines: Vec<Line> = (0..200)
        .map(|index| {
            let i = f64::from(index);
            line(
                &index.to_string(),
                (i * 0.37) % 1.0,
                (i * 0.013) % 0.9,
                0.1,
                0.02 + (i % 7.0) * 0.01,
            )
        })
        .collect();
    assert_eq!(reading_order(lines).len(), 200);
}

#[test]
fn redaction_stays_inside_its_box() {
    let source = RgbaImage::from_fn(200, 100, |x, y| {
        Rgba([
            (x * 37 % 256) as u8,
            (y * 91 % 256) as u8,
            (x * y % 256) as u8,
            255,
        ])
    });
    let area = Rect {
        x: 0.25,
        y: 0.2,
        width: 0.5,
        height: 0.6,
    };
    for style in [
        Style::Blur,
        Style::Pixelate,
        Style::Fill(Rgba([0, 0, 0, 255])),
    ] {
        let mut image = source.clone();
        redact(
            &mut image,
            area,
            Redaction {
                style,
                strength: 0.7,
            },
        );
        assert_eq!(image.get_pixel(10, 10), source.get_pixel(10, 10));
        assert_eq!(image.get_pixel(190, 90), source.get_pixel(190, 90));
        assert_ne!(
            image.get_pixel(100, 50),
            source.get_pixel(100, 50),
            "{style:?}"
        );
    }
    let mut boxed = source.clone();
    redact(
        &mut boxed,
        area,
        Redaction {
            style: Style::Fill(Rgba([0, 0, 0, 255])),
            strength: 0.7,
        },
    );
    assert_eq!(boxed.get_pixel(60, 30), &Rgba([0, 0, 0, 255]));
    let mut pixelated = source.clone();
    redact(
        &mut pixelated,
        area,
        Redaction {
            style: Style::Pixelate,
            strength: 1.0,
        },
    );
    assert_eq!(pixelated.get_pixel(51, 78), pixelated.get_pixel(55, 75));
}

fn greenscreen() -> RgbaImage {
    RgbaImage::from_fn(160, 120, |x, y| {
        if (40..120).contains(&x) && (30..90).contains(&y) {
            Rgba([200, 40, 40, 255])
        } else {
            Rgba([0, 177, 64, 255])
        }
    })
}

#[test]
fn background_fill_and_trim_apply_to_color_keying() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(dir.path(), "green.png", &greenscreen());
    let out = dir.path().join("white.png");
    let output = run(
        "remove-background",
        json!({ "input": [input.display().to_string()], "color": "#00b140", "fill": "white", "output": out.display().to_string() }),
    )
    .unwrap();
    assert_eq!(output.data["width"], 160);
    let white = image::open(&out).unwrap().to_rgba8();
    assert_eq!(white.get_pixel(2, 2), &Rgba([255, 255, 255, 255]));
    assert_eq!(white.get_pixel(80, 60), &Rgba([200, 40, 40, 255]));

    let out = dir.path().join("color.png");
    run(
        "remove-background",
        json!({ "input": [input.display().to_string()], "color": "#00b140", "fill": "color", "fill_color": "#112233", "trim": true, "output": out.display().to_string() }),
    )
    .unwrap();
    let colored = image::open(&out).unwrap().to_rgba8();
    assert_eq!(colored.dimensions(), (80, 60));
    assert!(colored.pixels().all(|pixel| pixel.0[3] == 255));

    let out = dir.path().join("blur.png");
    run(
        "remove-background",
        json!({ "input": [input.display().to_string()], "color": "#00b140", "fill": "blur", "output": out.display().to_string() }),
    )
    .unwrap();
    let blurred = image::open(&out).unwrap().to_rgba8();
    assert_eq!(blurred.get_pixel(2, 2).0[3], 255);
    assert_eq!(blurred.get_pixel(80, 60), &Rgba([200, 40, 40, 255]));

    let out = dir.path().join("cut.png");
    run(
        "remove-background",
        json!({ "input": [input.display().to_string()], "color": "#00b140", "output": out.display().to_string() }),
    )
    .unwrap();
    assert_eq!(
        image::open(&out).unwrap().to_rgba8().get_pixel(2, 2).0[3],
        0
    );

    let error = run(
        "remove-background",
        json!({ "input": [input.display().to_string()], "mode": "subject", "color": "#00b140" }),
    )
    .unwrap_err();
    assert_ne!(ErrorKind::of(&error), ErrorKind::Failed, "{error:#}");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn vision_tools_are_unsupported_off_macos() {
    let dir = tempfile::tempdir().unwrap();
    let input = save(dir.path(), "plain.png", &gradient(40, 30));
    let path = input.display().to_string();
    for (tool, args) in [
        ("image-to-text", json!({ "input": path })),
        ("detect-faces", json!({ "input": path })),
        ("blur-faces", json!({ "input": [path] })),
        (
            "remove-background",
            json!({ "input": [path], "mode": "subject" }),
        ),
    ] {
        let error = run(tool, args).unwrap_err();
        assert_eq!(ErrorKind::of(&error), ErrorKind::Unsupported, "{tool}");
        let message = error.to_string();
        assert!(
            message.contains("only available on macOS"),
            "{tool}: {message}"
        );
        assert!(message.contains("Vision"), "{tool}: {message}");
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::fs;

    use super::super::text_draw::{Align, Face, paint, render};
    use super::*;

    fn text_image(lines: &[&str], size: f32, width: u32, height: u32) -> RgbaImage {
        let font = Face::Bold.font().unwrap();
        let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        let mask = render(&font, size, &lines, Align::Left);
        let mut canvas = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
        paint(&mut canvas, &mask, 40, 30, Rgba([0, 0, 0, 255]), 1.0);
        canvas
    }

    fn boxes_are_normalized(list: &Value) {
        for entry in list.as_array().unwrap() {
            for key in ["x", "y", "width", "height"] {
                let value = entry[key].as_f64().unwrap();
                assert!((0.0..=1.0).contains(&value), "{key} = {value}");
            }
            assert!(entry["x"].as_f64().unwrap() + entry["width"].as_f64().unwrap() <= 1.000_001);
            assert!(entry["y"].as_f64().unwrap() + entry["height"].as_f64().unwrap() <= 1.000_001);
        }
    }

    #[test]
    fn image_to_text_reads_rendered_words() {
        let dir = tempfile::tempdir().unwrap();
        let image = text_image(
            &["HELLO KIMOYO", "", "", "", "OPEN 24 HOURS"],
            96.0,
            1400,
            900,
        );
        let input = save(dir.path(), "sign.png", &image);
        let path = input.display().to_string();
        for (language, accuracy) in [
            ("auto", "accurate"),
            ("en-US", "fast"),
            ("de-DE", "accurate"),
        ] {
            let output = run(
                "image-to-text",
                json!({ "input": path, "language": language, "accuracy": accuracy }),
            )
            .unwrap();
            let upper = output.text.to_uppercase();
            assert!(
                upper.contains("HELLO"),
                "{language} {accuracy}: {}",
                output.text
            );
            assert!(
                upper.contains("KIMOYO"),
                "{language} {accuracy}: {}",
                output.text
            );
            assert!(
                upper.contains("HOURS"),
                "{language} {accuracy}: {}",
                output.text
            );
            assert_eq!(output.data["width"], 1400);
            assert_eq!(output.data["height"], 900);
            let lines = &output.data["lines"];
            boxes_are_normalized(lines);
            let first = &lines[0];
            assert!(
                first["text"]
                    .as_str()
                    .unwrap()
                    .to_uppercase()
                    .contains("HELLO")
            );
            assert!(first["y"].as_f64().unwrap() < 0.3, "{first}");
            let confidence = first["confidence"].as_f64().unwrap();
            assert!((0.0..=1.0).contains(&confidence));
            if accuracy == "accurate" {
                assert!(output.text.contains("\n\n"), "{}", output.text);
            }
        }
    }

    #[test]
    fn image_to_text_finds_nothing_in_a_plain_or_tiny_image() {
        let dir = tempfile::tempdir().unwrap();
        for (name, image) in [
            (
                "plain.png",
                RgbaImage::from_pixel(300, 200, Rgba([240, 240, 240, 255])),
            ),
            (
                "tiny.png",
                RgbaImage::from_pixel(2, 2, Rgba([0, 0, 0, 255])),
            ),
        ] {
            let input = save(dir.path(), name, &image);
            let output = run(
                "image-to-text",
                json!({ "input": input.display().to_string() }),
            )
            .unwrap();
            assert_eq!(output.text, "");
            assert_eq!(output.data["lines"], json!([]));
        }
    }

    #[test]
    fn detect_faces_reports_normalized_top_left_boxes() {
        let dir = tempfile::tempdir().unwrap();
        let plain = save(dir.path(), "plain.jpg", &gradient(320, 240));
        let output = run(
            "detect-faces",
            json!({ "input": plain.display().to_string() }),
        )
        .unwrap();
        assert_eq!(output.data["faces"], json!([]));
        assert_eq!(output.data["text"], json!([]));
        assert!(output.text.contains("0 faces"), "{}", output.text);

        let sign = save(
            dir.path(),
            "sign.png",
            &text_image(&["PRIVATE"], 120.0, 1200, 900),
        );
        let output = run(
            "detect-faces",
            json!({ "input": sign.display().to_string(), "text": true }),
        )
        .unwrap();
        let text = output.data["text"].as_array().unwrap();
        assert!(!text.is_empty(), "{}", output.data);
        boxes_are_normalized(&output.data["text"]);
        assert!(text[0]["y"].as_f64().unwrap() < 0.3, "{}", output.data);
        assert!(output.text.contains("text area"), "{}", output.text);
    }

    #[test]
    fn blur_faces_copies_images_without_faces_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let input = save(dir.path(), "plain.jpg", &gradient(320, 240));
        let out = dir.path().join("out.jpg");
        let output = run(
            "blur-faces",
            json!({ "input": [input.display().to_string()], "output": out.display().to_string() }),
        )
        .unwrap();
        assert_eq!(output.data["faces"], 0);
        assert_eq!(output.data["text"], 0);
        assert_eq!(fs::read(&out).unwrap(), fs::read(&input).unwrap());

        let second = save(dir.path(), "second.png", &gradient(64, 48));
        let folder = dir.path().join("batch");
        let output = run(
            "blur-faces",
            json!({ "input": [input.display().to_string(), second.display().to_string()], "output": format!("{}/", folder.display()) }),
        )
        .unwrap();
        assert_eq!(output.data["faces"], json!([0, 0]));
        assert_eq!(output.data["text"], json!([0, 0]));
        assert_eq!(output.files.len(), 2);
    }

    #[test]
    fn blur_faces_hides_text_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let image = text_image(&["AB 123 CD"], 120.0, 1000, 400);
        let input = save(dir.path(), "plate.png", &image);
        for style in ["blur", "pixelate", "box"] {
            let out = dir.path().join(format!("{style}.png"));
            let output = run(
                "blur-faces",
                json!({ "input": [input.display().to_string()], "text": true, "style": style, "color": "#ff0000", "output": out.display().to_string() }),
            )
            .unwrap();
            assert!(
                output.data["text"].as_u64().unwrap() >= 1,
                "{}",
                output.data
            );
            let result = image::open(&out).unwrap().to_rgba8();
            assert_eq!(result.dimensions(), image.dimensions());
            assert_ne!(result, image);
            assert_eq!(result.get_pixel(995, 395), image.get_pixel(995, 395));
            if style == "box" {
                assert!(
                    result
                        .pixels()
                        .any(|pixel| *pixel == Rgba([255, 0, 0, 255]))
                );
            }
        }
    }

    #[test]
    fn blur_faces_keeps_animations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("anim.gif");
        {
            let file = fs::File::create(&path).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            encoder
                .set_repeat(image::codecs::gif::Repeat::Finite(3))
                .unwrap();
            let frames = [
                text_image(&["STOP"], 110.0, 600, 300),
                RgbaImage::from_pixel(600, 300, Rgba([255, 255, 255, 255])),
                text_image(&["EXIT"], 110.0, 600, 300),
            ];
            for frame in frames {
                encoder
                    .encode_frame(image::Frame::from_parts(
                        frame,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(250, 1),
                    ))
                    .unwrap();
            }
        }
        let out = dir.path().join("hidden.gif");
        let output = run(
            "blur-faces",
            json!({ "input": [path.display().to_string()], "text": true, "output": out.display().to_string() }),
        )
        .unwrap();
        assert_eq!(output.data["frames"], 3);
        assert!(
            output.data["text"].as_u64().unwrap() >= 1,
            "{}",
            output.data
        );
        let animation = super::super::animation::read(&out, super::super::Format::Gif)
            .unwrap()
            .unwrap();
        assert_eq!(animation.frames.len(), 3);
        assert_eq!(
            super::super::animation::delay_ms(animation.frames[0].1),
            250
        );
        assert!(matches!(
            animation.repeat,
            image::codecs::gif::Repeat::Finite(3)
        ));
    }

    #[test]
    fn subject_mode_cuts_out_or_reports_no_subject() {
        let dir = tempfile::tempdir().unwrap();
        let image = RgbaImage::from_fn(800, 600, |x, y| {
            let dx = f64::from(x) - 400.0;
            let dy = f64::from(y) - 300.0;
            if dx.hypot(dy) < 180.0 {
                Rgba([230, 30, 40, 255])
            } else {
                let shade = 200 + (y * 40 / 600) as u8;
                Rgba([shade, shade, shade, 255])
            }
        });
        let input = save(dir.path(), "disc.png", &image);
        for (fill, trim, name) in [
            ("transparent", false, "cut.png"),
            ("white", true, "white.webp"),
            ("blur", false, "blur.tiff"),
        ] {
            let out = dir.path().join(name);
            match run(
                "remove-background",
                json!({ "input": [input.display().to_string()], "mode": "subject", "fill": fill, "trim": trim, "output": out.display().to_string() }),
            ) {
                Ok(_) => {
                    let result = image::open(&out).unwrap().to_rgba8();
                    if trim {
                        assert!(result.width() < 800 && result.height() < 600);
                    } else {
                        assert_eq!(result.dimensions(), (800, 600));
                        let corner = result.get_pixel(5, 5).0[3];
                        assert_eq!(corner, if fill == "transparent" { 0 } else { 255 });
                        assert_eq!(result.get_pixel(400, 300).0[3], 255);
                    }
                }
                Err(error) => {
                    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid, "{error:#}");
                    assert!(
                        error.to_string().contains("No clear subject was found"),
                        "{error:#}"
                    );
                }
            }
        }
        let flat = save(
            dir.path(),
            "flat.png",
            &RgbaImage::from_pixel(300, 200, Rgba([128, 128, 128, 255])),
        );
        let error = run(
            "remove-background",
            json!({ "input": [flat.display().to_string()], "mode": "subject" }),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("No clear subject was found"),
            "{error:#}"
        );
    }

    #[test]
    fn many_inputs_run_one_after_another() {
        let dir = tempfile::tempdir().unwrap();
        let inputs: Vec<String> = (0..24)
            .map(|index| {
                save(
                    dir.path(),
                    &format!("p{index}.png"),
                    &gradient(120 + index, 90),
                )
                .display()
                .to_string()
            })
            .collect();
        let folder = dir.path().join("many");
        let output = run(
            "blur-faces",
            json!({ "input": inputs, "text": true, "output": format!("{}/", folder.display()) }),
        )
        .unwrap();
        assert_eq!(output.files.len(), 24);
    }
}
